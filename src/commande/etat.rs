//! Le rendu de `lydite etat` : la chaîne des vagues montrées, et le code de sortie qu'elle vaut.

use std::collections::HashSet;
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use super::memoire::ecrire_d_un_bloc;
use crate::branchements::dossier::{FICHIER, compter_les_notes, lire_avec_lancements, sonder, taille_du_fil};
use crate::coeur::erreur::Refus;
use crate::coeur::fil::{
    self, Evenement, Foi, LancementLu, Lecture, Main, Note, SceauLu, SceauVague, Vague, Verdict, correction_de, etat,
    relecture_de, relectures_de,
};
use crate::coeur::texte;
use crate::conduite::publication::recu_de;
use crate::conduite::tentative::IMPOSSIBLE;

mod objet;

/// Ce que `status` et `wait` écrivent : le texte de la dernière vague, ou, sous `--json`, l'objet de tout le fil.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Forme {
    Texte,
    Json,
}

/// `lydite etat` dans ce dossier de Kraken : les écarts du fil sur stderr, un refus chacun, puis la chaîne de la
/// dernière vague sur stdout (voir `montrees`), vue à l'heure de la lecture. Un fil absent est un fil vide. Le premier
/// sceau (`vague.sceau`) qui ne tient plus se nomme sur stderr (sa vague, ses octets), et la sortie est 2, comme pour
/// un fil qu'on ne lit pas, sans l'état. Le sceau montre une ligne changée ou retirée avant lui ; il ne montre ni une
/// ligne ajoutée après lui, ni un fil réécrit avec des sceaux refaits.
///
/// Cette aide d'essai ne sonde pas le dossier ([`etat_en`] le fait) : un essai qui mène une vague dans son propre
/// processus tient lui-même le dossier, et `status` le dirait en cours.
#[cfg(test)]
pub(crate) fn etat_dans(dossier: &Path) -> Result<ExitCode, Refus> {
    rendre_avec(Forme::Texte, dossier, false, None, false, &mut std::io::stdout(), &mut std::io::stderr())
}

/// [`etat_dans`] sous cette forme : sous `Json`, même code, mêmes mots sur stderr, et rien sur stdout quand le code est
/// 2. Elle sonde toujours le dossier, avant de lire le fil, et passe à [`rendre_avec`] ce qu'elle a vu : un lancement
/// qui le tient.
pub(crate) fn etat_en(forme: Forme, dossier: &Path) -> Result<ExitCode, Refus> {
    let tenu = sonder(dossier)?;
    rendre_avec(forme, dossier, false, None, tenu, &mut std::io::stdout(), &mut std::io::stderr())
}

/// [`etat_dans`] avec la sortie et la sortie d'erreur en paramètres, pour que les tests lisent ce qu'elle dit.
#[cfg(test)]
pub(crate) fn etat_ecrivant(dossier: &Path, sortie: &mut dyn Write, erreur: &mut dyn Write) -> Result<ExitCode, Refus> {
    rendre_avec(Forme::Texte, dossier, false, None, false, sortie, erreur)
}

/// Ce que `lydite attendre` dit sur stderr quand le dossier tenu s'est libéré sans qu'aucune note soit venue.
pub(crate) const SANS_VAGUE: &str = "the launch that was awaited opened no wave and advanced none";

/// Le temps entre deux sondes du dossier de `lydite attendre`.
pub(crate) const PAUSE_DE_L_ATTENTE: Duration = Duration::from_secs(2);

/// Ce que `lydite attendre` laisse à un lancement pour ouvrir sa vague quand le dossier n'est pas encore tenu.
pub(crate) const DELAI_D_OUVERTURE: Duration = Duration::from_secs(60);

/// `lydite attendre` : attend tant qu'un lancement tient le dossier ([`sonder`]), puis dit la dernière vague comme
/// `lydite etat`, mais seulement si le fil a bougé pendant l'attente : il porte au moins une note de plus qu'au départ
/// (une vague neuve en est un cas). Le code est celui de `etat` (0 menée à bout et verte, 1 sinon), avec un 1 de plus
/// pour une dernière vague finie sans son sceau de fin (un lancement tué), même sans note de plus, 3 pour un lancement
/// interrompu (la dernière vague a son `vague.lancement` sans son `vague.fin`, et le dossier est libre), qui l'emporte
/// sur ce 1, et 2 pour un fil illisible ou un sceau rompu, jugés avant. Si le dossier a été tenu puis libéré sans note
/// de plus (un lancement refusé avant d'ouvrir sa vague), elle ne dit aucune vague : un message sur stderr et la
/// sortie 2. Si le dossier n'est pas tenu quand elle part, elle laisse `delai` (en pauses de `pause`), compté depuis
/// `depart`, à une note pour venir, au fil ou par le dossier tenu ; sans l'un ni l'autre, elle le dit sur stderr et
/// sort en 2. Tant que le dossier est tenu, elle ne compte rien : elle attend la fin.
pub(crate) fn attendre_dans(
    forme: Forme,
    dossier: &Path,
    depart: Instant,
    delai: Duration,
    pause: Duration,
) -> Result<ExitCode, Refus> {
    let pauses = u32::try_from(delai.as_millis() / pause.as_millis().max(1)).unwrap_or(u32::MAX);
    let (sortie, erreur) = (&mut std::io::stdout(), &mut std::io::stderr());
    // Les pauses finissent à `pause`, puis deux fois `pause`, et ainsi de suite depuis le départ : ce que prennent la
    // première lecture du fil et les sondes est pris sur elles. En retard, une pause ne dort pas.
    let mut fin = depart;
    let mut dormir = || {
        fin += pause;
        std::thread::sleep(fin.saturating_duration_since(Instant::now()));
    };
    attendre_en(forme, dossier, pauses, &mut dormir, sortie, erreur)
}

/// [`attendre_dans`] avec `pauses` sondes de grâce et la `pause` entre deux sondes en paramètre, pour que les tests
/// n'attendent pas en temps réel.
#[cfg(test)]
pub(crate) fn attendre_avec(dossier: &Path, pauses: u32, pause: &mut dyn FnMut()) -> Result<ExitCode, Refus> {
    attendre_ecrivant(dossier, pauses, pause, &mut std::io::stderr())
}

/// [`attendre_avec`] avec la sortie d'erreur en paramètre, pour que les tests lisent ce qu'elle dit.
#[cfg(test)]
pub(crate) fn attendre_ecrivant(
    dossier: &Path,
    pauses: u32,
    pause: &mut dyn FnMut(),
    erreur: &mut dyn Write,
) -> Result<ExitCode, Refus> {
    attendre_sur(dossier, pauses, pause, &mut std::io::stdout(), erreur)
}

/// [`attendre_ecrivant`] avec de plus la sortie en paramètre, pour que les tests lisent la vague qu'elle dit.
#[cfg(test)]
pub(crate) fn attendre_sur(
    dossier: &Path,
    pauses: u32,
    pause: &mut dyn FnMut(),
    sortie: &mut dyn Write,
    erreur: &mut dyn Write,
) -> Result<ExitCode, Refus> {
    attendre_en(Forme::Texte, dossier, pauses, pause, sortie, erreur)
}

/// [`attendre_dans`] avec tout en paramètre.
pub(crate) fn attendre_en(
    forme: Forme,
    dossier: &Path,
    pauses: u32,
    pause: &mut dyn FnMut(),
    sortie: &mut dyn Write,
    erreur: &mut dyn Write,
) -> Result<ExitCode, Refus> {
    let (avant, mut lus) = compter_les_notes(dossier)?;
    let (mut vu_tenu, mut restantes) = (false, pauses);
    loop {
        if sonder(dossier)? {
            vu_tenu = true;
            pause();
            continue;
        }
        // Le fil ne fait que s'allonger : de la taille déjà lue, il n'a pas de note de plus, et ne se relit pas.
        if taille_du_fil(dossier) != Some(lus) {
            let (notes, octets) = compter_les_notes(dossier)?;
            if notes > avant {
                return rendre_avec(forme, dossier, true, None, false, sortie, erreur);
            }
            lus = octets;
        }
        if vu_tenu {
            return rendre_avec(forme, dossier, true, Some(avant), false, sortie, erreur);
        }
        if restantes == 0 {
            let _ = writeln!(
                erreur,
                "no new wave in the thread, and no launch holds the folder {}: there is nothing to wait for",
                dossier.display()
            );
            return Ok(ExitCode::from(2));
        }
        restantes -= 1;
        pause();
    }
}

/// Ce que `rendre_avec` lit du fil en une fois : ses notes et écarts, ses sceaux, ses vagues, et ses lancements.
struct Relu {
    lecture: Lecture,
    sceaux: Vec<SceauLu>,
    rompu: Option<SceauVague>,
    vagues: Vec<Vague>,
    lancements: Vec<LancementLu>,
}

impl Relu {
    /// Le fil de `dossier`, lu une fois.
    fn de(dossier: &Path) -> Result<Relu, Refus> {
        let ((lecture, issues, sceaux, rompu), lancements) = lire_avec_lancements(dossier)?;
        let evenements: Vec<Evenement> = lecture.notes.iter().map(|note| note.evenement.clone()).collect();
        let mut vagues = etat(&evenements);
        fil::porter_issues(&mut vagues, &issues);
        fil::dater(&mut vagues, &lecture.notes);
        Ok(Relu { lecture, sceaux, rompu, vagues, lancements })
    }

    /// La dernière vague du fil porte un `vague.lancement` et aucun `vague.fin` : le lancement qui l'a ouverte n'a pas
    /// écrit sa sortie. Il court encore, ou il est mort : la sonde du dossier le dit.
    fn sans_fin(&self) -> bool {
        let Some(derniere) = self.vagues.last() else {
            return false;
        };
        let ouvert = |lu: &LancementLu| matches!(lu, LancementLu::Ouvert(ouverture) if ouverture.vague == derniere.id);
        let sorti = |lu: &LancementLu| matches!(lu, LancementLu::Sorti(sortie) if sortie.vague == derniere.id);
        self.lancements.iter().any(ouvert) && !self.lancements.iter().any(sorti)
    }

    /// Le code que le lancement a noté (`vague.fin`) pour la dernière vague du fil ; `None` sans vague, ou sans fin.
    fn sortie_de_la_derniere(&self) -> Option<u8> {
        let derniere = self.vagues.last()?;
        self.lancements.iter().find_map(|lu| match lu {
            LancementLu::Sorti(sortie) if sortie.vague == derniere.id => Some(sortie.code),
            _ => None,
        })
    }
}

/// Ce que `lydite status` écrit en dernier quand un lancement tient le dossier.
const LIGNE_EN_COURS: &str = "A launch is running: what is above is the wave it leads, or the one before it if it has \
                              not opened its own yet.";

/// Ce que `lydite status` écrit après le dernier reçu quand le lancement de la dernière vague est mort sans sa fin.
const LIGNE_INTERROMPUE: &str =
    "Interrupted: the launch ended without its closing line (vague.fin); what is counted above is partial.";

/// `etat_dans`, et avec `sceau_exige` la règle de `attendre` : la dernière vague montrée doit porter son sceau de fin.
/// Avec `Some(avant)` (le nombre de notes au départ de `attendre`), un fil qui n'a pas plus de notes qu'alors et dont
/// la dernière vague montrée n'est pas sans son sceau de fin ne dit aucune vague : sortie 2, sans rien sur stdout.
/// Un sceau rompu se juge avant, puis l'interruption : la dernière vague du fil a son `vague.lancement` sans son
/// `vague.fin`, et aucun lancement ne tient le dossier. Elle se dit même sans note de plus, l'emporte sur la règle du
/// sceau de fin, et sort en 3.
///
/// `tenu` est ce que `status` a vu en sondant le dossier avant de lire (`etat_en`) : un lancement le tient. Alors le
/// code est 1, jamais 0, et le texte finit par [`LIGNE_EN_COURS`] (après « no wave » sans aucune vague) ; sous
/// `--json`, la clé `running` est vraie. `wait` passe faux : il a attendu la fin du lancement. Un lancement interrompu
/// (3), un sceau rompu et un fil illisible (2) se jugent comme avant, sans cette ligne.
///
/// Une dernière vague du fil qui a son `vague.fin` sur un code autre que 0 ne rend jamais 0, pour `status` comme pour
/// `wait` : le lancement est sorti en échec, même si cette vague, elle, semble menée à bout. Sans `vague.fin` (un fil
/// d'avant), la règle d'avant reste. Quand aucun lancement ne tient le dossier et que tout ce qui se montre est mené à
/// bout, une ligne va alors sur stderr (« nothing above is red, but the launch of the last wave ended with code <n>:
/// what stopped it is on its own output »), en texte comme sous `--json`, et le code reste 1 : sans elle, une vague
/// verte à l'écran et un code 1 ne disent pas pourquoi. Une vague rouge à l'écran n'ajoute rien.
///
/// Deux limites, sans code : un lancement refusé avant d'ouvrir sa vague ne laisse rien au fil, et `status` ne le voit
/// que tant qu'il tient le dossier ; `wait` peut suivre le lancement d'après s'il prend le dossier entre deux sondes.
fn rendre_avec(
    forme: Forme,
    dossier: &Path,
    sceau_exige: bool,
    avant: Option<usize>,
    tenu: bool,
    sortie: &mut dyn Write,
    erreur: &mut dyn Write,
) -> Result<ExitCode, Refus> {
    let mut relu = Relu::de(dossier)?;
    let mut interrompue = false;
    // Le dossier ne se sonde que si la fin manque. Libre, le fil se relit, et la seconde lecture décide : un lancement
    // qui écrit sa fin et sort entre la lecture et la sonde n'est pas dit interrompu.
    if relu.rompu.is_none() && relu.sans_fin() && !sonder(dossier)? {
        relu = Relu::de(dossier)?;
        interrompue = relu.sans_fin();
    }
    // Sans sa fin, et pas interrompu : un lancement tient le dossier.
    let court = relu.sans_fin() && !interrompue;
    // Un lancement vu tenir le dossier, puis mort sans sa fin avant la seconde sonde : il est interrompu, non en cours.
    let tenu = tenu && !interrompue;
    let sortie_de_la_derniere = relu.sortie_de_la_derniere();
    let Relu { lecture: Lecture { notes, ecarts }, sceaux, rompu, vagues, lancements } = relu;
    for (_, refus) in &ecarts {
        let _ = writeln!(erreur, "{refus}");
    }
    // Un sceau qui ne correspond plus : une ligne d'avant lui a changé ou disparu. Le fil ne se lit plus comme sûr.
    if let Some(sceau) = rompu {
        dire_le_sceau_rompu(erreur, dossier, &sceau);
        return Ok(ExitCode::from(2));
    }
    let maintenant = fil::instant(fil::maintenant());
    let ecrire = |sortie: &mut dyn Write| -> Result<(), Refus> {
        if forme == Forme::Json {
            let compte = (sceaux.len(), ecarts.len());
            let objet = objet::dire(&vagues, &lancements, compte, &maintenant, court, tenu);
            return ecrire_d_un_bloc(sortie, (objet + "\n").as_bytes()).map(drop);
        }
        let vide = vagues.is_empty();
        let dit = if vide { aucune_vague(dossier) } else { rendu_selon(&vagues, &notes, &maintenant, interrompue) };
        let _ = writeln!(sortie, "{dit}");
        if tenu {
            let _ = writeln!(sortie, "{LIGNE_EN_COURS}");
        }
        Ok(())
    };
    if interrompue {
        return ecrire(sortie).map(|()| ExitCode::from(3));
    }
    let montrees = montrees(&vagues);
    let tuee = sceau_exige && sans_sceau_de_fin(&montrees, &sceaux);
    if avant.is_some_and(|avant| notes.len() <= avant) && !tuee {
        let _ = writeln!(erreur, "{SANS_VAGUE}");
        return Ok(ExitCode::from(2));
    }
    ecrire(sortie)?;
    if tuee {
        let _ = match sortie_de_la_derniere {
            Some(code) => writeln!(
                erreur,
                "the last wave has no closing seal (vague.sceau): the launch ended with code {code} without sealing \
                 it; what stopped it is on its own output"
            ),
            None => writeln!(
                erreur,
                "the last wave has no closing seal (vague.sceau): the launch ended without writing it, probably killed"
            ),
        };
        return Ok(ExitCode::FAILURE);
    }
    // Un lancement sorti en échec n'est pas vert, même si sa dernière vague semble menée à bout ; et un lancement qui
    // tient le dossier n'a pas fini.
    let echec = sortie_de_la_derniere.filter(|&code| code != 0);
    let menees = toutes_menees_a_bout(&montrees, &vagues);
    // Rien n'est rouge à l'écran, et le code est pourtant 1 : la ligne dit pourquoi.
    if let (false, true, Some(code)) = (tenu, menees, echec) {
        let _ = writeln!(
            erreur,
            "nothing above is red, but the launch of the last wave ended with code {code}: what stopped it is on its \
             own output"
        );
    }
    let vert = !tenu && echec.is_none() && menees;
    Ok(if vert { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}

/// Ce que `lydite status`, `lydite memory`, `lydite memory recall`, et `lydite wait` quand il rend une vague (sans
/// lancement à attendre, il sort sans juger les sceaux), disent sur la sortie d'erreur du premier sceau du fil de
/// `dossier` qui ne tient plus : sa vague, ses octets, et comment repartir. Ils sortent alors en 2. Un lancement le dit
/// aussi, avant toute main, et continue. Le fil est en ajout seul : ce sceau reste rompu à chaque lecture tant que le
/// fichier est là.
pub(crate) fn dire_le_sceau_rompu(erreur: &mut dyn Write, dossier: &Path, sceau: &SceauVague) {
    let _ = writeln!(
        erreur,
        "the thread no longer matches the seal of wave {}, noted at {} bytes: a line before it changed or \
         disappeared\n  fix: While no launch runs, move {} to another folder, and keep it: the next launch starts a \
         new thread. The waves noted so far no longer show, and the spend that the daily quota counts starts again \
         from zero.",
        texte::en_ligne(&sceau.vague),
        sceau.octets,
        dossier.join(FICHIER).display()
    );
}

/// Un lancement scelle la vague qu'il mène à chacune de ses sorties : aucune des vagues montrées n'a son sceau, c'est
/// qu'il a été tué (ou que le sceau ne s'est pas écrit). Un découpage seul (`--observer`) ne scelle rien et n'en doit
/// pas : la dernière vague montrée qui n'est qu'un découpage pris n'est pas dite sans sceau.
fn sans_sceau_de_fin(montrees: &[&Vague], sceaux: &[SceauLu]) -> bool {
    let Some(derniere) = montrees.last() else {
        return false;
    };
    derniere.plan_pris.is_none() && !montrees.iter().any(|vague| sceaux.iter().any(|lu| lu.sceau.vague == vague.id))
}

/// Ce que `lydite etat` dit sans vague : « aucune vague », et l'ancien fil à tabulations (version 1) s'il reste seul,
/// qu'il ne lit pas.
fn aucune_vague(dossier: &Path) -> String {
    let m1 = dossier.join("fil");
    if m1.exists() {
        format!("no wave in the thread; the old tab-separated thread is no longer read: {}", m1.display())
    } else {
        "no wave".into()
    }
}

fn vague_de<'a>(vagues: &'a [Vague], id: &str) -> Option<&'a Vague> {
    vagues.iter().find(|vague| vague.id == id)
}

fn relecteur_de<'a>(vagues: &'a [Vague], id: &str) -> Option<&'a Vague> {
    vagues.iter().rev().find(|vague| vague.relit.as_deref() == Some(id))
}

/// La vague que `lydite etat` montre à la place de `vague` : une relecture, prise ou classée, ou une correction se
/// montre dans la vague qu'elle relit ou corrige. Le parcours suit les liens du fil, d'au plus autant de pas que le fil
/// a de vagues : un fil dont les liens bouclent ne fait pas boucler Kraken.
fn principale<'a>(vagues: &'a [Vague], vague: &'a Vague) -> &'a Vague {
    let mut courante = vague;
    for _ in vagues {
        let relue = courante.relecture.as_ref().map(|relecture| relecture.relue.as_str());
        let visee = courante.corrige.as_deref().or(relue).or(courante.relit.as_deref());
        match visee.and_then(|id| vague_de(vagues, id)) {
            Some(autre) => courante = autre,
            None => break,
        }
    }
    courante
}

/// Les vagues que `lydite etat` montre, en partant de la dernière du fil et en remontant ses liens : la dernière,
/// ramenée à sa vague principale (`principale`), puis celle qu'elle relance. Le découpage, la relecture et la
/// correction d'une vague se disent dans son texte (`bloc`), non comme des vagues de plus. Une vague déjà montrée
/// n'est pas reprise : des liens qui bouclent s'arrêtent là.
fn montrees(vagues: &[Vague]) -> Vec<&Vague> {
    let mut chaine: Vec<&Vague> = Vec::new();
    let mut courante = vagues.last();
    while let Some(vague) = courante.map(|vague| principale(vagues, vague)) {
        if chaine.iter().any(|vue| vue.id == vague.id) {
            break;
        }
        chaine.push(vague);
        courante = vague.relance_de.as_deref().and_then(|id| vague_de(vagues, id));
    }
    chaine.reverse();
    chaine
}

/// Le texte de `lydite etat` : le bloc de chaque vague montrée (voir `montrees`), séparés par une ligne vide, ou
/// « aucune vague ».
#[cfg(test)]
pub(crate) fn rendu(vagues: &[Vague], maintenant: &str) -> String {
    rendu_avec(vagues, &[], maintenant)
}

/// Le texte de `lydite etat` avec le reçu de chaque vague montrée, lu dans les `notes` du fil (voir `recu_de`).
#[cfg(test)]
pub(crate) fn rendu_avec(vagues: &[Vague], notes: &[Note], maintenant: &str) -> String {
    rendu_selon(vagues, notes, maintenant, false)
}

/// [`rendu_avec`], et avec `interrompue` le texte d'un lancement mort sans sa fin : une main qui courrait s'affiche
/// `interrupted, attempt <n>`, et la ligne [`LIGNE_INTERROMPUE`] finit le texte.
pub(crate) fn rendu_selon(vagues: &[Vague], notes: &[Note], maintenant: &str, interrompue: bool) -> String {
    let blocs: Vec<String> =
        montrees(vagues).into_iter().map(|vague| bloc(vague, vagues, notes, maintenant, interrompue)).collect();
    if blocs.is_empty() {
        return "no wave".into();
    }
    let texte = blocs.join("\n\n");
    if interrompue { format!("{texte}\n{LIGNE_INTERROMPUE}") } else { texte }
}

/// Le texte d'une vague : son objectif et sa branche, puis ses mains, sa relecture, sa correction, sa forge et enfin
/// son reçu (`ligne_du_recu`). Avec `interrompue`, ses mains qui courraient se disent interrompues.
/// Un découpage seul, observé ou dont aucune vague ne joue le plan, ne dit que sa propre ligne.
fn bloc(vague: &Vague, vagues: &[Vague], notes: &[Note], maintenant: &str, interrompue: bool) -> String {
    if let Some(taches) = vague.plan_pris {
        let ligne = ligne_du_decoupage(vague, taches, maintenant, interrompue);
        return std::iter::once(ligne).chain([ligne_du_recu(vagues, notes, &vague.id)]).collect::<Vec<_>>().join("\n");
    }
    let decoupage = vague.decoupage.iter().map(|id| match vague_de(vagues, id) {
        Some(d) => match d.plan_pris {
            Some(taches) => ligne_du_decoupage(d, taches, maintenant, interrompue),
            None => format!("Split: {id} · no plan in the thread"),
        },
        None => format!("Split: {id} · not in the thread"),
    });
    let entete = vague
        .assemblage
        .iter()
        .map(|(branche, preuve)| format!("branch: {} · proof: {}", texte::en_ligne(branche), texte::en_ligne(preuve)));
    let relectures = relectures_de(vagues, &vague.id);
    let relecture = match (relectures.is_empty(), relecteur_de(vagues, &vague.id)) {
        (false, _) => Some(ligne_de_la_relecture(&relectures)),
        (true, Some(relecteur)) => Some(ligne_du_relecteur(relecteur, maintenant, interrompue)),
        (true, None) => None,
    };
    let correction = correction_de(vagues, &vague.id).into_iter().flat_map(|correction| {
        lignes_des_mains(correction, maintenant, interrompue).into_iter().map(|ligne| format!("Correction: {ligne}"))
    });
    let forge = vague.forge.iter().flat_map(|forge| {
        let ci = match forge.ci {
            Some(fil::Couleur::Vert) => "CI green (observed)",
            Some(fil::Couleur::Rouge) => "CI red (observed)",
            None => "CI pending",
        };
        let pr = forge.pr.iter().map(move |pr| format!("PR {} · {} · {ci}", pr.numero, texte::en_ligne(&pr.url)));
        let refus = forge.refus.iter().map(|clair| texte::en_ligne(clair.lines().next().unwrap_or_default()));
        pr.chain(refus)
    });
    // L'objectif d'une vague née d'une issue est `Issue #<n>` ; sans ouverture au fil, son `vague.issue` le redit.
    let objectif = match vague.issue {
        Some(numero) if vague.objectif.is_empty() => format!("Issue #{numero}"),
        _ => texte::en_lignes(&vague.objectif),
    };
    let toutes = decoupage.chain(std::iter::once(objectif)).chain(entete);
    let mains = lignes_des_mains(vague, maintenant, interrompue);
    let toutes = toutes.chain(mains).chain(relecture).chain(correction).chain(forge);
    toutes.chain([ligne_du_recu(vagues, notes, &vague.id)]).collect::<Vec<_>>().join("\n")
}

/// La ligne de reçu de la vague `id` (`Recu::ligne`) : elle compte la vague, son découpage, ses relectures, ses
/// corrections et ses relances, de proche en proche, même quand une vague liée est montrée à part. Sans usage au fil,
/// le coût y est « inconnu ».
fn ligne_du_recu(vagues: &[Vague], notes: &[Note], id: &str) -> String {
    let recu = recu_de(vagues, notes, id);
    // Sous le coût, chacun sur une ligne à part : les jetons de chaque modèle, l'effort de chaque rôle, puis les
    // réglages de mesure, quand il y en a.
    let lignes = [recu.ligne(), recu.ligne_des_jetons(), recu.ligne_d_effort()].into_iter();
    let lignes = lignes.chain(recu.ligne_de_mesure());
    lignes.chain(recu.ligne_des_fichiers_verifies()).collect::<Vec<_>>().join("\n")
}

/// La ligne des relectures prises d'une vague, `relectures` n'étant pas vide : `Review: <n> remarks, <b> blocking`, et
/// pour une vague relue deux fois, `Review: <n1> remarks, <b1> blocking. Second review: <n2> remarks, <b2> blocking`.
/// Ce sont les deux premières relectures que le fil note.
fn ligne_de_la_relecture(relectures: &[&fil::Relecture]) -> String {
    let dit = |relecture: &fil::Relecture| format!("{} remarks, {} blocking", relecture.n, relecture.bloquantes);
    let seconde = relectures.get(1).map(|seconde| format!(". Second review: {}", dit(seconde))).unwrap_or_default();
    format!("Review: {}{seconde}", dit(relectures[0]))
}

/// La ligne d'un relecteur que le fil lie à une vague, sans relecture prise : `Review: main-<id>-1 · set aside (7016)
/// : <dernière ligne>` si sa main est classée, quelle que soit la foi, sinon `Review: main-<id>-1 · <état>`.
fn ligne_du_relecteur(relecteur: &Vague, maintenant: &str, interrompue: bool) -> String {
    let main = relecteur.mains.get(&1);
    let etat = match main {
        Some(main) if matches!(main.verdict, Some((Verdict::Classee, _))) => {
            format!("set aside (7016): {}", derniere_ligne(main.texte()))
        }
        _ => etat_selon(main, None, maintenant, interrompue),
    };
    format!("Review: main-{}-1 · {etat}", relecteur.id)
}

/// La ligne d'un découpage qui a pris un plan de `taches` tâches : `Split: <k> tasks · <main> · taken (observed)`.
/// Une prise que Kraken n'a pas rejouée porte son mot, comme dans une ligne de main.
fn ligne_du_decoupage(decoupage: &Vague, taches: usize, maintenant: &str, interrompue: bool) -> String {
    let main = decoupage.mains.get(&1);
    let etat = match main.and_then(|main| main.verdict) {
        Some((Verdict::Prise, Foi::Constate)) => "taken (observed)".to_string(),
        _ => etat_selon(main, None, maintenant, interrompue),
    };
    format!("Split: {taches} tasks · main-{}-1 · {etat}", decoupage.id)
}

/// Les lignes des mains d'une vague, de 1 à n (et au-delà si le fil en nomme davantage) : `main-<vague>-<n>`, l'id de
/// sa tâche si la vague a un plan, son état (`etat_de`), puis le mot de son mur et celui de son fournisseur.
fn lignes_des_mains(vague: &Vague, maintenant: &str, interrompue: bool) -> Vec<String> {
    let plus_grande = vague.mains.last_key_value().map_or(0, |(n, _)| *n);
    let assemblees = assemblees_de(vague);
    let ligne = |n: usize| {
        let main = vague.mains.get(&n);
        let id = main.and_then(|main| main.tache.as_ref()).map_or_else(String::new, |(id, _)| format!(" {id}"));
        let etat = etat_selon(main, assemblees.as_ref(), maintenant, interrompue);
        format!("main-{}-{n}{id} : {etat}{}{}", vague.id, mot_du_mur(main), mot_du_fournisseur(main))
    };
    (1..=vague.n.max(plus_grande)).map(ligne).collect()
}

/// Une vague à plan : les ids de ses tâches assemblées, de quoi dire ce qu'une tâche attend encore. `None` pour des
/// copies.
fn assemblees_de(vague: &Vague) -> Option<HashSet<&str>> {
    vague.assemblage.is_some().then(|| {
        let taches = vague.mains.values().filter(|main| matches!(main.issue, Some(fil::Issue::Assemblee)));
        taches.filter_map(|main| main.tache.as_ref()).map(|(id, _)| id.as_str()).collect()
    })
}

/// Le mot du mur de la dernière tentative d'une main, précédé de « · » pour finir sa ligne ; rien sans lancement ni
/// constat. Le constat qui dit le mur actif ou non l'emporte : « constaté » veut dire ce que Claude Code a répondu,
/// pas la tenue du mur. À défaut, le lancement dit ce que le profil demande : « déclaré ». Rien ne se lit de la
/// plateforme.
fn mot_du_mur(main: Option<&Main>) -> String {
    let Some((_, tentative)) = main.and_then(|main| main.tentatives.last_key_value()) else {
        return String::new();
    };
    let mot = match (tentative.mur_actif, tentative.mur) {
        (Some(true), _) => "wall active (observed)",
        (Some(false), _) => "wall inactive (observed)",
        (None, Some(fil::Mur::Exige)) => "wall required (declared)",
        (None, Some(fil::Mur::Natif)) => "wall required, native (declared)",
        (None, Some(fil::Mur::Demande)) => "wall requested, not required (declared)",
        (None, None) => return String::new(),
    };
    format!(" · {mot}")
}

/// Le fournisseur de la dernière tentative d'une main, précédé de « · » pour finir sa ligne ; rien sans
/// `main.fournisseur`. Il est toujours déclaré : le profil nomme le serveur où la main parle, et Kraken n'a pas lu ce
/// qu'il répond. Une main déclarée `sonnet` sur un autre fournisseur ne passe donc pas pour du Claude.
fn mot_du_fournisseur(main: Option<&Main>) -> String {
    let derniere = main.and_then(|main| main.tentatives.last_key_value());
    let fournisseur = derniere.and_then(|(_, tentative)| tentative.fournisseur.as_deref());
    fournisseur.map_or_else(String::new, |hote| format!(" · provider {} (declared)", texte::en_ligne(hote)))
}

/// Ce qu'une main affiche, dans cet ordre de préséance : « assembled » ; son refus, par la première ligne de
/// `refus_en_clair` ; son verdict, « taken, waiting to be assembled » dans une vague à plan ; « no news since
/// <échéance> (inferred) », si sa dernière tentative n'a pas fini et que son échéance est passée à `maintenant` ;
/// « running » avec sa tentative ; « waiting », de ses dépendances non encore assemblées dans une vague à plan. Une
/// classée affiche la dernière ligne de son erreur, et un verdict déclaré porte son mot.
#[cfg(test)]
fn etat_de(main: Option<&Main>, assemblees: Option<&HashSet<&str>>, maintenant: &str) -> String {
    etat_selon(main, assemblees, maintenant, false)
}

/// [`etat_de`], et avec `interrompue` (le lancement est mort sans sa fin) une main qui courrait, ou dont l'échéance est
/// passée sans nouvelles, s'affiche « interrupted, attempt <n> » : plus aucune main ne court. Les autres états ne
/// changent pas.
fn etat_selon(main: Option<&Main>, assemblees: Option<&HashSet<&str>>, maintenant: &str, interrompue: bool) -> String {
    let declaree = |foi| if foi == Foi::Declare { ", declared, not proven" } else { "" };
    let raison = || derniere_ligne(main.map_or("", Main::texte));
    match etat_de_main(main, assemblees, maintenant, interrompue) {
        EtatDeMain::Assemblee => "assembled".into(),
        EtatDeMain::Refusee { code, regle, preuve, correction } => {
            let clair = fil::refus_en_clair(code, regle, preuve, correction);
            texte::en_ligne(clair.lines().next().unwrap_or_default())
        }
        EtatDeMain::Impossible => format!("{IMPOSSIBLE}{}", raison()),
        EtatDeMain::Classee(foi) => format!("set aside{}: {}", declaree(foi), raison()),
        EtatDeMain::Prise(foi) => {
            let attente = if assemblees.is_some() { ", waiting to be assembled" } else { "" };
            format!("taken{}{attente}", declaree(foi))
        }
        EtatDeMain::Interrompue(tentative) => format!("interrupted, attempt {tentative}"),
        EtatDeMain::SansNouvelles(echeance) => format!("no news since {echeance} (inferred)"),
        EtatDeMain::EnCours(tentative) => format!("running, attempt {tentative}"),
        EtatDeMain::Attente(manque) if manque.is_empty() => "waiting".into(),
        EtatDeMain::Attente(manque) => format!("waiting for {}", manque.join(", ")),
    }
}

/// Où en est une main : ce que le texte et l'objet de `lydite status` disent tous deux, dans l'ordre de préséance de
/// [`etat_selon`].
enum EtatDeMain<'a> {
    Assemblee,
    Refusee {
        code: u16,
        regle: &'a str,
        preuve: &'a str,
        correction: &'a str,
    },
    Impossible,
    Classee(Foi),
    Prise(Foi),
    /// Le lancement est mort pendant cette tentative.
    Interrompue(usize),
    /// Sa dernière tentative n'a pas fini, et cette échéance est passée.
    SansNouvelles(&'a str),
    EnCours(usize),
    /// Rien n'a commencé ; les dépendances non encore assemblées, dans une vague à plan.
    Attente(Vec<&'a str>),
}

fn etat_de_main<'a>(
    main: Option<&'a Main>,
    assemblees: Option<&HashSet<&str>>,
    maintenant: &str,
    interrompue: bool,
) -> EtatDeMain<'a> {
    let Some(main) = main else { return EtatDeMain::Attente(Vec::new()) };
    match (&main.issue, main.verdict) {
        (Some(fil::Issue::Assemblee), _) if assemblees.is_some() => EtatDeMain::Assemblee,
        (Some(fil::Issue::Refusee { code, regle, preuve, correction }), _) => {
            EtatDeMain::Refusee { code: *code, regle, preuve, correction }
        }
        (_, Some((Verdict::Impossible, _))) => EtatDeMain::Impossible,
        (_, Some((Verdict::Classee, foi))) => EtatDeMain::Classee(foi),
        (_, Some((Verdict::Prise, foi))) => EtatDeMain::Prise(foi),
        (_, None) => match main.tentatives.last_key_value() {
            // Sans fin à son échéance, une main n'est pas dite expirée : Kraken a pu s'arrêter, et n'en sait rien.
            Some((tentative, _)) if interrompue => EtatDeMain::Interrompue(*tentative),
            Some((tentative, lue)) => match main.echeances.get(tentative) {
                Some(echeance) if lue.couleur.is_none() && echeance.as_str() <= maintenant => {
                    EtatDeMain::SansNouvelles(echeance)
                }
                _ => EtatDeMain::EnCours(*tentative),
            },
            None => {
                let depend = main.tache.iter().flat_map(|(_, depend)| depend);
                let manque = depend.map(String::as_str).filter(|id| assemblees.is_some_and(|a| !a.contains(id)));
                EtatDeMain::Attente(manque.collect())
            }
        },
    }
}

/// La dernière ligne non vide d'un texte venu d'une main, ses contrôles écrits (`coeur::texte`).
fn derniere_ligne(brut: &str) -> String {
    texte::en_ligne(brut.lines().map(str::trim).rfind(|ligne| !ligne.is_empty()).unwrap_or_default())
}

/// Toutes les mains de la vague ont pris, et chaque prise est constatée : la vague en compte n, de 1 à n, et chacune a
/// pris sur la vérification que Kraken a rejouée. Une prise déclarée n'y compte pas.
fn toutes_prises(vague: &Vague) -> bool {
    let prise = |n: usize| vague.mains.get(&n).and_then(|main| main.verdict) == Some((Verdict::Prise, Foi::Constate));
    vague.n > 0 && vague.mains.len() == vague.n && (1..=vague.n).all(prise)
}

/// Toutes les tâches de la vague à plan sont assemblées : la vague en compte n, de 1 à n, et l'issue de chacune est
/// l'assemblage que Kraken a noté (`vague.fusion`). Une prise n'y compte pas : elle attend encore son assemblage.
fn toutes_assemblees(vague: &Vague) -> bool {
    let assemblee =
        |n: usize| vague.mains.get(&n).is_some_and(|main| matches!(main.issue, Some(fil::Issue::Assemblee)));
    vague.n > 0 && vague.mains.len() == vague.n && (1..=vague.n).all(assemblee)
}

/// Ce que le code 0 de `lydite etat` demande de la vague : toutes ses tâches assemblées si elle a un plan ; sinon, pour
/// des copies, toutes ses mains prises et constatées.
fn menee_a_bout(vague: &Vague) -> bool {
    if vague.assemblage.is_some() { toutes_assemblees(vague) } else { toutes_prises(vague) }
}

/// Ce que le code 0 de `lydite etat` demande, en plus de `menee_a_bout`, d'une vague qui joue un plan découpé ou
/// qu'une relecture a relue : le découpage qu'elle joue a un plan au fil, et sa main est prise et constatée ; une
/// correction qu'elle a est assemblée ; un relecteur qui la relit a rendu sa relecture ; et ses remarques bloquantes,
/// s'il y en a, ont leur correction. Une vague sans lien de découpage ni de relecture n'a rien de plus à faire.
fn satellites_a_bout(vague: &Vague, vagues: &[Vague]) -> bool {
    let pris = |d: &Vague| d.plan_pris.is_some() && toutes_prises(d);
    let decoupage_pris = vague.decoupage.as_deref().is_none_or(|id| vague_de(vagues, id).is_some_and(pris));
    let bloquantes = relecture_de(vagues, &vague.id).map_or(0, |relecture| relecture.bloquantes);
    let corrigee = match correction_de(vagues, &vague.id) {
        Some(correction) => toutes_assemblees(correction),
        None => bloquantes == 0,
    };
    let relue = relecture_de(vagues, &vague.id).is_some() || relecteur_de(vagues, &vague.id).is_none();
    decoupage_pris && relue && corrigee
}

/// Ce que le code 0 de `lydite etat` demande des vagues montrées (voir `montrees`), et rien n'étant affirmé s'il n'y en
/// a aucune. Chacune est menée à bout, et ses liens de découpage, de relecture et de correction aussi
/// (`satellites_a_bout`). Si la dernière a des notes de forge, de plus : aucune n'a de refus de forge, et la dernière
/// CI lue est verte, celle de la dernière vague qui en a une. Une vague sans note de forge garde la règle d'une vague
/// à plan.
fn toutes_menees_a_bout(montrees: &[&Vague], vagues: &[Vague]) -> bool {
    let a_bout = montrees.iter().all(|vague| menee_a_bout(vague) && satellites_a_bout(vague, vagues));
    let Some(derniere) = montrees.last() else {
        return true;
    };
    if derniere.forge.is_none() {
        return a_bout;
    }
    let forges: Vec<_> = montrees.iter().filter_map(|vague| vague.forge.as_ref()).collect();
    let sans_refus = forges.iter().all(|forge| forge.refus.is_none());
    let verte = forges.iter().rev().find_map(|forge| forge.ci) == Some(fil::Couleur::Vert);
    a_bout && sans_refus && verte
}

#[cfg(test)]
mod tests;
