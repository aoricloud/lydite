//! L'épreuve d'un plan (`lydite rehearse`) : la vague du plan jouée en série et sans main. À la place de chaque main,
//! Lydite pose dans un bac neuf les fichiers que le commit de référence change et que la tâche peut écrire ; le reste
//! se joue par les fonctions de la vague : la pose, la mise en forme et la preuve, chaque jugement, le gel, la fusion
//! et la preuve du plan (`Assemblage`). Elle n'écrit rien au fil, ne prend ni quota, ni bail, ni verrou, et retire ce
//! qu'elle a posé.

use std::path::Path;
use std::time::Instant;

use super::main_qui_change_avant_la_preuve;
use super::{Constatation, Posee, constater_le_rouge, dans_ses_fichiers, efforts_permis, en_clair, main_qui_change};
use super::{dossiers_ecrits_en_entier, modeles_a_prix, poser_un_fichier, poses_posables, textes_exacts};
use crate::branchements::bac::{poser, retirer_de_force};
use crate::branchements::git::{faire, geste, lecons_du_commit};
use crate::branchements::srt::{FinDuRejeu, Jeu, rejouer, rejouer_et_finir};
use crate::coeur::cles::CleVue;
use crate::coeur::erreur::{Code, Refus};
use crate::coeur::fil::lot;
use crate::coeur::plan::{Plan, Rouge, Tache, couvre, topologique};
use crate::coeur::profil::Profil;
use crate::coeur::texte::{en_ligne, en_lignes};
use crate::conduite::assemblage::{Assemblage, epingles_du_plan, epingles_tenues, ouvrir};
use crate::conduite::tentative::Pris;

/// Les dernières lignes d'un rouge attendu que l'épreuve montre, les vides sautées : assez pour voir pourquoi il est
/// rouge.
const FIN_MONTREE: usize = 12;

/// Un plan à éprouver : ce que `launch --plan` lirait, et le commit de référence.
pub(crate) struct Epreuve<'a> {
    pub(crate) depot: &'a Path,
    pub(crate) dossier: &'a Path,
    pub(crate) profil: &'a Profil,
    pub(crate) plan: &'a Plan,
    /// Le contenu des fichiers que le plan pose, tel que la ligne de commande l'a lu.
    pub(crate) poses: &'a [Posee],
    /// Le sha d'où part l'épreuve.
    pub(crate) base: &'a str,
    /// Ce que l'humain a nommé : un sha, une branche, une étiquette.
    pub(crate) reference: &'a str,
}

/// La référence, lue et jugée ([`Epreuve::lire_la_reference`]).
struct Reference<'a> {
    fin: String,
    /// Les chemins qu'elle change depuis la base : eux seuls se posent.
    changes: Vec<String>,
    /// Les tâches, dans l'ordre où elles se jouent.
    ordre: Vec<&'a Tache>,
    /// Pour chacune, dans cet ordre, le dernier commit dont le titre est son seul id.
    etats: Vec<Option<String>>,
}

impl<'a> Epreuve<'a> {
    /// Joue l'épreuve et la dit ligne à ligne. Rend vrai si chaque tâche est prise et que la branche finit sur les
    /// fichiers de la référence. Un refus vient avant toute preuve, sauf celui d'une base rouge (6022).
    pub(crate) fn jouer(&self, dire: &mut dyn FnMut(&str)) -> Result<bool, Refus> {
        // Les refus de `launch --plan` avant sa première main, puis celui de la référence. Dans son ordre pour Claude
        // Code ; sous la sorte `commande`, un lancement juge l'effort et le prix d'abord.
        poses_posables(self.depot, self.base, self.poses)?;
        dossiers_ecrits_en_entier(self.depot, self.base, self.plan)?;
        efforts_permis(self.profil, self.plan)?;
        modeles_a_prix(self.profil, self.plan)?;
        lecons_du_commit(self.depot, self.base)?;
        let reference = self.lire_la_reference()?;
        let vague = format!("rehearsal-{}", lot());
        dire(&format!("{vague} · base {} · reference {}", self.base, reference.fin));
        let debut = Instant::now();
        let preuve = self.plan.preuve.as_deref().unwrap_or_default();
        let mut assemblage = ouvrir(self.depot, self.dossier, self.profil, &vague, self.base, preuve)?;
        dire(&format!("base: the plan's proof is green ({} s)", debut.elapsed().as_secs()));
        // D'ici au retrait, rien ne sort de la fonction : ce que l'épreuve a posé se retire toujours.
        // raccourci : tuée en route, elle laisse ses worktrees, sa branche et ses `.tmp`, comme une vague tuée, sous un
        // id qu'aucune autre ne reprend ; monter avec le nœud, qui rangera
        let (mut prises, mut deja_vertes, mut sans_apport) = (Vec::new(), Vec::new(), Vec::new());
        for (rang, tache) in reference.ordre.iter().enumerate() {
            let id = tache.id.as_str();
            if let Some(attendue) = tache.depend.iter().find(|attendue| !prises.contains(&attendue.as_str())) {
                dire(&format!("{id}: skipped, it depends on {attendue}"));
                continue;
            }
            match self.une_tache(&reference, rang, &vague, &mut assemblage, dire) {
                Ok((deja_verte, apport)) => {
                    prises.push(id);
                    deja_vertes.extend(deja_verte.then_some(id));
                    sans_apport.extend((!apport).then_some(id));
                }
                Err(erreur) => dire(&format!("{id}: red: {}", en_lignes(erreur.trim_end()))),
            }
        }
        // Un git qui ne dit pas les écarts en fait un : rien ne prouve alors que la branche finit sur la référence.
        let ecarts = self.changes(assemblage.tete(), &reference.fin).map_or_else(
            |vu| vec![vu],
            |ecarts| ecarts.into_iter().filter(|chemin| reference.changes.contains(chemin)).collect(),
        );
        if let Err(vu) = assemblage.retirer() {
            dire(&format!("cannot remove what the rehearsal laid: {}", en_lignes(&vu)));
        }
        let entiere = prises.len() == reference.ordre.len();
        let mut fin = format!("{} of {} tasks pass", prises.len(), reference.ordre.len());
        if entiere && !ecarts.is_empty() {
            fin.push_str(&format!("; the branch does not end on the reference: {}", en_ligne(&ecarts.join(", "))));
        }
        let redites = [
            ("already green before the task", deja_vertes),
            ("the reference adds nothing beyond the placed files", sans_apport),
        ];
        for (quoi, ids) in redites {
            if !ids.is_empty() {
                fin.push_str(&format!("; {quoi}: {}", ids.join(", ")));
            }
        }
        dire(&fin);
        Ok(entiere && ecarts.is_empty())
    }

    /// Une tâche, comme la vague la mène, la référence à la place de sa main. Prise, rend ce que la dernière ligne en
    /// redit : si sa preuve était déjà verte avant elle, et si la référence ajoute à ses fichiers posés.
    fn une_tache(
        &self,
        reference: &Reference<'a>,
        rang: usize,
        vague: &str,
        assemblage: &mut Assemblage<'_>,
        dire: &mut dyn FnMut(&str),
    ) -> Result<(bool, bool), String> {
        let tache = reference.ordre[rang];
        let id = &tache.id;
        let main = format!("main-{vague}-{}", rang + 1);
        let bac = self.dossier.join("bacs").join(&main);
        let depart = if tache.depend.is_empty() { self.base } else { assemblage.tete() }.to_string();
        let jeu = Constatation {
            profil: self.profil,
            depot: self.depot,
            dossier: self.dossier,
            main: &main,
            tentative: 1,
            bac: &bac,
            depart: &depart,
            tache,
            commande: tache.preuve.as_deref().or(self.plan.preuve.as_deref()).unwrap_or_default(),
            journal: &self.dossier.join(format!("verif-{main}.tmp")),
        };
        if matches!(tache.rouge, Some(Rouge::Declare)) {
            dire(&format!("{id}: `red : declared` is not played: only a hand names its test file"));
        }
        // La preuve de la tâche, sur le départ nu, dans un bac à part : rouge avant la tâche, verte après elle. Celle
        // du plan (la tâche n'a pas la sienne, ou la redit) est verte à son départ, la base ou la dernière fusion :
        // rien à jouer. Sous `red : <file>`, `constater_le_rouge` joue mieux : le départ plus le seul essai.
        let propre = tache.preuve.is_some() && tache.preuve != self.plan.preuve;
        let deja_verte = match &tache.rouge {
            Some(Rouge::Nommes(_)) => false,
            _ if !propre => {
                dire(&format!("{id}: its proof is the plan's, already green before the task"));
                true
            }
            _ => {
                let ((verif, rejeu), fin, _) = sur_le_depart(&jeu, dire)?;
                dire(&match (fin, rejeu) {
                    (FinDuRejeu::Verte, _) => format!("{id}: its proof is already green before the task"),
                    // Un programme que la coquille ne lance pas (126, 127) est rouge ici, comme toute preuve rouge.
                    (FinDuRejeu::Rouge | FinDuRejeu::Introuvable(_), _) => {
                        format!("{id}: its proof is red before the task:\n{}", fin_montree(&verif.unwrap_or_default()))
                    }
                    (_, rejeu) => {
                        let vu = en_lignes(&rejeu.err().unwrap_or_default());
                        format!("{id}: its proof does not end by itself before the task: {vu}")
                    }
                });
                fin == FinDuRejeu::Verte
            }
        };
        poser(self.depot, &bac, &["--detach"], &depart)?;
        let issue = self.dans_le_bac(reference, rang, &jeu, assemblage, dire);
        if let Err(vu) = retirer_de_force(self.depot, &bac) {
            dire(&format!("{id}: cannot remove its sandbox {}: {}", bac.display(), en_lignes(&vu)));
        }
        issue.map(|apport| (deja_verte, apport))
    }

    /// Ce qui se joue dans le bac d'une tâche, posé sur son départ : les fichiers du plan, ceux de la référence, la
    /// preuve, le jugement, puis la fusion. Rend si la référence ajoute quelque chose aux fichiers que le plan pose.
    fn dans_le_bac(
        &self,
        reference: &Reference<'a>,
        rang: usize,
        jeu: &Constatation<'_>,
        assemblage: &mut Assemblage<'_>,
        dire: &mut dyn FnMut(&str),
    ) -> Result<bool, String> {
        let (tache, bac, debut) = (jeu.tache, jeu.bac, Instant::now());
        let (id, epingles) = (&tache.id, epingles_du_plan(self.plan));
        for posee in self.poses.iter().filter(|posee| posee.tache == *id) {
            let temporaire = self.dossier.join(format!("pose-{}.tmp", jeu.main));
            poser_un_fichier(bac, &temporaire, &posee.fichier, &posee.octets).map_err(|vu| {
                format!("the file {} that the plan places is not placed: {}", en_ligne(&posee.fichier), en_ligne(&vu))
            })?;
        }
        // La dernière tâche à pouvoir écrire un fichier reçoit son état final ; une d'avant, celui de son commit.
        let mut apport = false;
        for (source, derniere) in [(Some(&reference.fin), true), (reference.etats[rang].as_ref(), false)] {
            let Some(source) = source else { continue };
            for chemin in self.changes(jeu.depart, source)? {
                let ecrivaines = qui_ecrit(&reference.ordre, &chemin);
                let sien = ecrivaines.contains(&rang) && (ecrivaines.last() == Some(&rang)) == derniere;
                if sien && reference.changes.contains(&chemin) {
                    let nom = format!(":(literal){chemin}");
                    faire(geste(bac, &["restore", "--source", source, "--worktree", "--", &nom]))?;
                    apport |= !tache.poses.iter().any(|(posee, _)| *posee == chemin);
                }
            }
        }
        if !apport {
            dire(&format!("{id}: the reference adds nothing beyond its placed files"));
        }
        // Les jugements de la vague, dans l'ordre de `Vague::depart` : un jugement de plus là-bas s'ajoute ici.
        let proteges = self.profil.proteges();
        // Le changement se juge d'abord avant la mise en forme et la preuve, comme dans `tenter` : ce qu'elles
        // écrivent ne passe pas pour la référence.
        main_qui_change_avant_la_preuve(bac, jeu.depart, id, &epingles, proteges)?;
        // Une mise en forme ratée n'arrête rien, comme dans la vague : la preuve juge.
        if let Some(forme) = &self.plan.forme {
            let _ = rejouer(self.profil, forme, bac, jeu.journal);
        }
        rejouer(self.profil, jeu.commande, bac, jeu.journal).1?;
        dire(&format!("{id}: its proof is green ({} s)", debut.elapsed().as_secs()));
        let pris = dans_ses_fichiers(bac, jeu.depart, tache, proteges, Pris { sortie: String::new(), prouve: true })?;
        textes_exacts(bac, tache, pris)?;
        epingles_tenues(bac, jeu.depart, id, &epingles, proteges)?;
        // Le second moment : sur ce qui reste dans le bac, une fois la mise en forme et la preuve passées.
        main_qui_change(bac, jeu.depart, proteges)?;
        if let Some(rouge @ Rouge::Nommes(essais)) = &tache.rouge {
            let (_, verif) = constater_le_rouge(jeu, rouge, "", &mut Vec::new(), &mut CleVue::default())?;
            // À plusieurs lignes, la fin de la sortie suit la ligne de Lydite qui nomme chaque essai seul.
            let alone = if essais.len() > 1 { ", then with each `red` line alone" } else { "" };
            dire(&format!(
                "{id}: red first, with only {}{alone}:\n{}",
                rouge.fichiers().join(", "),
                fin_montree(&verif)
            ));
        }
        let (fichiers, debut) = (tache.fichiers.as_deref(), Instant::now());
        let propres = self.plan.propres(&[tache]);
        let (jouees, issue) = assemblage.fusionner_et_noter_le_gel(
            bac,
            jeu.depart,
            id,
            fichiers,
            rang + 1,
            &epingles,
            &propres,
            |_| Ok(()),
            |_, _| Ok(()),
            |_, _| Ok(()),
        );
        issue.map_err(|refus| en_clair(&refus))?;
        // La preuve de la vague est la première des preuves jouées : les autres sont celles des tâches entrées.
        let autres = match jouees.heures.len().saturating_sub(1) {
            0 => String::new(),
            1 => " and so is 1 other proof".to_string(),
            n => format!(" and so are {n} other proofs"),
        };
        dire(&format!("{id}: merged, the plan's proof is green{autres} ({} s)", debut.elapsed().as_secs()));
        Ok(apport)
    }

    /// Lit la référence et la juge, avant tout bac (6039) : un commit qui descend de la base et y change quelque
    /// chose ; chaque fichier qu'il change, une tâche peut l'écrire ([`qui_ecrit`]) ; quand plusieurs le peuvent, leurs
    /// `fichiers` le disent, chacune sauf la dernière a son commit, titré de son seul id, et ces commits se suivent
    /// dans l'ordre où les tâches se jouent.
    fn lire_la_reference(&self) -> Result<Reference<'a>, Refus> {
        let refus = |vu: String| {
            let correction = "Give --reference one commit that descends from the base and holds the work of every \
                              task. When several tasks may write one file, commit each of them in turn, in the order \
                              they are played (the plan's, each after the tasks it depends on), titled by the task's \
                              id alone. At most one task goes without `fichiers`.";
            Refus::new(Code::ReferenceRefusee, vu, correction)
        };
        let (depot, base, nom) = (self.depot, self.base, self.reference);
        let lire = |args: &[&str]| faire(geste(depot, args));
        let fin = lire(&["rev-parse", "--verify", "-q", "--end-of-options", &format!("{nom}^{{commit}}")])
            .map_err(|_| refus(format!("{nom:?} names no commit of {}", depot.display())))?;
        let fin = fin.trim().to_string();
        lire(&["merge-base", "--is-ancestor", base, &fin])
            .map_err(|_| refus(format!("{fin} does not descend from the base {base}")))?;
        let changes = self.changes(base, &fin).map_err(refus)?;
        if changes.is_empty() {
            return Err(refus(format!("{fin} changes nothing from the base {base}")));
        }
        // `--first-parent` : une seule ligne de commits, du plus neuf au plus vieux. `--no-show-signature` : le
        // `log.showSignature` du dépôt visé lancerait son `gpg.program` hors du mur.
        let plage = format!("{base}..{fin}");
        let lus = lire(&["log", "--first-parent", "--no-show-signature", "--format=%H %s", &plage, "--"]);
        let lus = lus.map_err(refus)?;
        let titres: Vec<(&str, &str)> = lus.lines().filter_map(|ligne| ligne.split_once(' ')).collect();
        let ordre = ordre(self.plan);
        let place = |id: &str| titres.iter().position(|(_, titre)| *titre == id);
        let places: Vec<Option<usize>> = ordre.iter().map(|tache| place(&tache.id)).collect();
        for chemin in &changes {
            let (ecrivaines, vu) = (qui_ecrit(&ordre, chemin), en_ligne(chemin));
            let Some((_, avant)) = ecrivaines.split_last() else {
                return Err(refus(format!("the reference changes {vu}, which no task may write")));
            };
            let ids = ecrivaines.iter().map(|&rang| ordre[rang].id.as_str()).collect::<Vec<_>>().join(", ");
            // Sans `fichiers`, rien ne dit à laquelle il revient, et une tâche passerait grâce au travail d'une autre.
            if avant.iter().any(|&rang| ordre[rang].fichiers.is_none()) {
                return Err(refus(format!("{ids} may all write {vu}, because none of them has `fichiers`")));
            }
            if let Some(&rang) = avant.iter().find(|&&rang| places[rang].is_none()) {
                return Err(refus(format!("{ids} may all write {vu}, and no commit is titled {}", ordre[rang].id)));
            }
            let siennes: Vec<usize> = ecrivaines.iter().filter_map(|&rang| places[rang]).collect();
            if !siennes.is_sorted_by(|avant, apres| avant > apres) {
                return Err(refus(format!("{ids} may all write {vu}, and their commits are not in this order")));
            }
        }
        let etats = places.iter().map(|place| place.map(|place| titres[place].0.to_string())).collect();
        Ok(Reference { fin, changes, ordre, etats })
    }

    /// Les chemins que git dit changés entre deux commits, depuis la racine du dépôt (`--no-relative` : le dépôt visé
    /// peut en être un sous-dossier).
    // raccourci : sous Windows, un renommage de la seule casse (`Nom` vers `nom`) rougit à tort ; monter quand un plan
    // en demande un
    fn changes(&self, avant: &str, apres: &str) -> Result<Vec<String>, String> {
        let args = ["diff", "--name-only", "--no-relative", "-z", "--no-renames", avant, apres, "--"];
        Ok(faire(geste(self.depot, &args))?.split_terminator('\0').map(str::to_string).collect())
    }
}

/// La preuve de la tâche sur son départ nu, dans un bac à part, retiré de force quelle qu'en soit la fin.
fn sur_le_depart(jeu: &Constatation<'_>, dire: &mut dyn FnMut(&str)) -> Result<Jeu, String> {
    let bac = jeu.dossier.join("bacs").join(format!("{}-nu", jeu.main));
    poser(jeu.depot, &bac, &["--detach"], jeu.depart)?;
    let joue = rejouer_et_finir(jeu.profil, jeu.commande, &bac, jeu.journal);
    if let Err(vu) = retirer_de_force(jeu.depot, &bac) {
        dire(&format!("{}: cannot remove its sandbox {}: {}", jeu.tache.id, bac.display(), en_lignes(&vu)));
    }
    Ok(joue)
}

/// Les tâches dans l'ordre où l'épreuve les joue : celui du plan, chacune après celles dont elle dépend.
// raccourci : un seul ordre, quand la vague suit l'ordre d'arrivée de ses mains : un `depend` oublié peut passer ;
// monter vers un second ordre si une vague tombe sur un besoin que l'épreuve n'a pas vu
fn ordre(plan: &Plan) -> Vec<&Tache> {
    let rang = |id: &String| plan.taches.iter().position(|tache| tache.id == *id);
    let dependances: Vec<Vec<usize>> =
        plan.taches.iter().map(|tache| tache.depend.iter().filter_map(rang).collect()).collect();
    topologique(&dependances).into_iter().map(|rang| &plan.taches[rang]).collect()
}

/// Les rangs des tâches qui peuvent écrire `chemin` : celles dont les `fichiers` le couvrent ; à défaut seulement,
/// celles qui n'ont pas de `fichiers`, que rien ne borne.
fn qui_ecrit(ordre: &[&Tache], chemin: &str) -> Vec<usize> {
    let le_couvre = |tache: &Tache| tache.fichiers.iter().flatten().any(|entree| couvre(entree, chemin));
    let couvert = ordre.iter().any(|tache| le_couvre(tache));
    let peut = |tache: &Tache| if couvert { le_couvre(tache) } else { tache.fichiers.is_none() };
    (0..ordre.len()).filter(|&rang| peut(ordre[rang])).collect()
}

/// Les dernières lignes non vides d'une sortie, en retrait.
fn fin_montree(sortie: &str) -> String {
    let lignes: Vec<&str> = sortie.lines().filter(|ligne| !ligne.trim().is_empty()).collect();
    let montrees = &lignes[lignes.len().saturating_sub(FIN_MONTREE)..];
    montrees.iter().map(|ligne| format!("  {}", en_lignes(ligne))).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests;
