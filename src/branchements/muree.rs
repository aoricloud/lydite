//! La main murée : une main qui n'est pas Claude Code (`sorte = commande`), que Lydite lance tout entière dans son mur
//! natif ([`crate::branchements::natif`]), le même que celui de sa preuve, plus l'hôte de son modèle et la copie de son
//! conducteur ; et, de ce que ses règles ouvrent, la main ne renomme ni n'ôte aucun dossier qui y mène
//! ([`crate::coeur::natif::Regles::tenus`]). Restent hors de cette règle un lien recréé, et les dossiers qui mènent à
//! `bwrap` et à `lydite-reseau`, que ce mur ajoute après elle.
//!
//! Lydite n'y lance qu'un script, le conducteur du profil, par `<programme> -I <conducteur>`, d'une copie des
//! octets que l'humain a acceptés ([`conducteur_accepte`]) : `-I` garde Python de charger un fichier du bac. Il lui
//! écrit une ligne sur son entrée, sa demande ([`protocole::demande`]), qui porte la clé, puis la ferme ; la clé n'est
//! ni dans une variable, ni dans un argument, ni dans un fichier. Il lit ensuite la ligne `result` que Claude Code
//! écrit aussi ([`Partie::rendre`]) : le reste de la sortie se jette, une fois la clé cherchée. Rien de ce que la main
//! dit n'est cru au-delà.
//!
//! Pour `lydite doctor`, et avant la première main d'un lancement, le conducteur se joue une fois à blanc dans ce même
//! mur ([`a_blanc`]) : il forme son agent, sans tâche, sans clé et sans réseau.

use std::fmt::{self, Display, Formatter};
use std::fs::{self, OpenOptions};
use std::io::{self, ErrorKind, Read};
use std::iter;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use crate::branchements::claude::{Borne, Echue, ErreurMain, Partie, ecouter, path_de_lydite, sans_ses_restes};
use crate::branchements::dossier::octets_du_fichier;
use crate::branchements::natif::{DeLaMain, MurDeLaMain, journal_du_filtre, murer, verser};
use crate::branchements::processus::{echeance, lancer};
use crate::coeur::cles::{fins_de, masquer, porte_une_trace, traces_de};
use crate::coeur::empreinte::{hex, sha256};
use crate::coeur::fil::lot;
use crate::coeur::json::Json;
use crate::coeur::profil::Profil;
use crate::coeur::protocole::{self, Constat, Ligne};
use crate::coeur::texte::en_ligne;

/// Ce que Lydite garde de la main : les marques de la coquille du mur, son résultat, et la fin de ses erreurs.
const BORNE: Borne = Borne { octets: 4 << 20, sorte };

/// La ligne que la coquille du mur écrit sur la sortie de la main, juste avant de lui céder la place : sans elle, rien
/// de la main n'a tourné.
const PARTIE: &str = "lydite: the hand starts";

/// La ligne qu'elle écrit à la place, quand le mur s'est formé sans le `programme` du profil : rien de la main n'a
/// tourné, et le mur n'y est pour rien.
const SANS_PROGRAMME: &str = "lydite: no program in the wall";

/// La sorte d'une ligne que Lydite lit : la marque du départ, celle du programme absent, ou le résultat. Un conducteur
/// peut écrire les marques aussi : son résultat se garde quand même.
fn sorte(ligne: &[u8]) -> Option<u8> {
    let ligne = ligne.trim_ascii_end();
    match protocole::lire_ligne(ligne) {
        _ if ligne == PARTIE.as_bytes() => Some(0),
        _ if ligne == SANS_PROGRAMME.as_bytes() => Some(1),
        Ok(Ligne::Resultat(_)) => Some(2),
        _ => None,
    }
}

/// Le temps d'un essai à blanc : former un agent prend des secondes, une minute sur une machine chargée.
pub(crate) const ESSAI: Duration = Duration::from_secs(120);

/// La place de la copie du conducteur : rien ne s'y écrit sans elle, et la copie s'efface quand elle tombe, une panique
/// comprise.
struct Copie(PathBuf);

impl Drop for Copie {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Joue la main de `profil` dans `bac`, sous son mur, jusqu'à son `delai_main` : `consigne`, sous le modèle `modele`,
/// avec `kraken` si elle juge (l'exécutable de Lydite est alors en tête de son `PATH`). `reseau` est le journal de son
/// filtre réseau, à elle seule, où sa clé se masque une fois qu'elle a fini ([`verser`]), et la copie de son conducteur
/// se pose à côté, le temps qu'elle tourne. Rend son constat, toujours : `jamais_partie` tant que rien n'a été lancé,
/// et son compte ensuite, même perdu. Son dossier temporaire, où un agent range son état, s'efface dès qu'elle est lue.
pub(crate) fn jouer(
    profil: &Profil,
    bac: &Path,
    consigne: &str,
    modele: &str,
    kraken: bool,
    reseau: PathBuf,
) -> (Constat, Result<String, ErreurMain>) {
    let mut constat = Constat { jamais_partie: true, ..Constat::default() };
    let jeu = mener(profil, bac, consigne, modele, kraken, &reseau, &mut constat);
    constat.cle.hote = verser(&journal_du_filtre(&reseau), &reseau, profil.cle_a_chercher());
    (constat, sans_ses_restes(bac, jeu))
}

fn mener(
    profil: &Profil,
    bac: &Path,
    consigne: &str,
    modele: &str,
    kraken: bool,
    reseau: &Path,
    constat: &mut Constat,
) -> Result<String, ErreurMain> {
    let delai = profil.delai_main();
    let (Some(fournisseur), Some(prix)) = (profil.fournisseur(), profil.prix(modele)) else {
        return Err(format!("hand: no key, or no price for the model {modele}: it does not start").into());
    };
    let path = if kraken { Some(path_de_lydite()?) } else { None };
    let copie = Copie(reseau.with_extension("conducteur"));
    let (ligne, conducteur) = conducteur_accepte(profil, &copie, "").map_err(Echec::texte)?;
    let de_la_main = DeLaMain { journal: journal_du_filtre(reseau), conducteur, a_blanc: false };
    let (mur, mut commande) = murer(profil, &ligne, bac, de_la_main).map_err(|e| format!("hand: {e}"))?;
    if let Some(path) = path {
        commande.env("PATH", path);
    }
    commande.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    // Elle porte la clé : formée au dernier moment, elle ne va que sur l'entrée du conducteur.
    let demande = protocole::demande(Some(consigne), modele, fournisseur, &prix, &profil.plafond(), delai);
    let jeu = match lancer(&mut commande) {
        Err(e) => Err(format!("hand: cannot start its wall: {e}").into()),
        Ok(enfant) => {
            constat.jamais_partie = false;
            // Son délai court dès qu'elle part : préparer le mur et attendre le filtre n'en prend rien.
            let cle = profil.cle_a_chercher();
            let mut partie = ecouter(enfant, echeance(delai), delai, Some(BORNE), cle);
            let jeu = partie.resultat(demande, constat).and_then(|resultat| {
                // Ce qu'elle répond, lu : sur sa ligne, le JSON peut échapper un signe de la clé.
                let dit = protocole::resultat(&resultat).unwrap_or_else(|erreur| erreur);
                constat.cle.dite = porte_une_trace(dit.as_bytes(), &fins_de(cle));
                partie.rendre(&resultat, constat)
            });
            constat.cle.dite |= partie.cle_vue;
            jeu
        }
    };
    finir(jeu, mur)
}

/// Ce qu'un essai à blanc a appris de la version de l'agent, tel que le conducteur le dit.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Essai {
    pub(crate) trouvee: Option<String>,
    pub(crate) essayee: Option<String>,
    /// Les liens que `lecture` nomme sous un dossier fermé, leur nom puis leur chemin réel : recréés en mémoire dans le
    /// mur, ils n'y sont pas tenus.
    pub(crate) liens: Vec<(PathBuf, PathBuf)>,
}

/// Pourquoi un essai à blanc a échoué.
#[derive(Debug)]
pub(crate) enum Echec {
    /// Le mur de la main ne s'est pas formé, préparé par Lydite ou monté par `bwrap`, et le conducteur n'a pas été
    /// lancé : ce qui a été dit.
    Mur(String),
    /// Le conducteur n'a pas formé son agent, ou son programme n'est pas dans le mur : ce qui a été dit, et ce que le
    /// mur ferme.
    Conducteur(String),
    /// Le conducteur a montré la clé du fournisseur, que Lydite ne lui donne pas, dans ce qu'il dit ou dans le nom d'un
    /// hôte : ce qui a été dit, sans elle.
    Cle(String),
}

impl Echec {
    /// Ce qui a été dit.
    fn texte(self) -> String {
        match self {
            Echec::Mur(erreur) | Echec::Conducteur(erreur) | Echec::Cle(erreur) => erreur,
        }
    }
}

/// Joue à blanc le conducteur de `profil` (`--check`), dans le mur de sa main et nulle part ailleurs : il forme son
/// agent, sans tâche ni clé, et dit la version qu'il a trouvée. Le filtre du réseau et son relais sont ceux d'une main,
/// mais aucun hôte n'y passe : c'est le mur, et non le conducteur, qui garde l'essai de tout appel. Il a [`ESSAI`] pour
/// finir. Son bac, un dossier neuf et vide du dossier de Lydite (`bacs/essai-<lot>`), et tout ce qui va avec
/// s'effacent ensuite.
pub(crate) fn a_blanc(profil: &Profil, dossier: &Path) -> Result<Essai, Echec> {
    a_blanc_en(profil, dossier, ESSAI)
}

/// Le bac d'un essai à blanc, et le journal de son filtre, si son nom est encore là : ils s'effacent quand il tombe,
/// sur toute sortie. Un bac qui ne s'efface pas se dit sur stderr.
// raccourci : un Lydite interrompu pendant l'essai (Ctrl+C) laisse tout ce que l'essai a posé, comme une main, sauf ce
// journal, ou vide si son filtre démarrait encore ; monter avec un rangement des restes au lancement suivant s'ils
// s'accumulent
struct LieuDEssai {
    bac: PathBuf,
    journal: PathBuf,
}

impl Drop for LieuDEssai {
    fn drop(&mut self) {
        if let Err(e) = fs::remove_dir_all(&self.bac)
            && e.kind() != ErrorKind::NotFound
        {
            eprintln!("the folder {} of the conductor's check is not erased: {e}", self.bac.display());
        }
        let _ = fs::remove_file(&self.journal);
    }
}

/// [`a_blanc`], dans ce `delai`.
pub(crate) fn a_blanc_en(profil: &Profil, dossier: &Path, delai: Duration) -> Result<Essai, Echec> {
    let modele = profil.modele().unwrap_or_default();
    let (Some(fournisseur), Some(prix)) = (profil.fournisseur(), profil.prix(modele)) else {
        return Err(Echec::Conducteur(format!("no key, or no price for the model {modele}: it is not tried")));
    };
    let lot = lot();
    let lieu = LieuDEssai {
        bac: dossier.join("bacs").join(format!("essai-{lot}")),
        journal: dossier.join(format!("verif-{lot}-essai.reseau")),
    };
    let LieuDEssai { bac, journal } = &lieu;
    fs::create_dir_all(bac).map_err(|e| Echec::Mur(format!("cannot make the folder {}: {e}", bac.display())))?;
    let copie = Copie(journal.with_extension("conducteur"));
    let (ligne, conducteur) = conducteur_accepte(profil, &copie, " --check")?;
    // Le filtre y écrit en clair les noms d'hôtes demandés, et l'ouvre avant de se dire prêt. Son nom s'ôte aussitôt,
    // avant que rien du conducteur ne tourne : un Lydite tué ensuite ne laisse pas ce journal, et tué plus tôt, il le
    // laisse vide. Lydite, qui le tient ouvert, le lit ensuite. Le rangement d'un lancement n'y suffirait pas :
    // `lydite doctor` joue cet essai sans tenir le dossier, et rien n'y dirait le journal fini.
    let sans_journal =
        |e: io::Error| Echec::Mur(format!("the log {} of the network filter cannot be used: {e}", journal.display()));
    let mut demandes =
        OpenOptions::new().read(true).append(true).create_new(true).open(journal).map_err(sans_journal)?;
    let de_la_main = DeLaMain { journal: journal.clone(), conducteur, a_blanc: true };
    let (mur, mut commande) = murer(profil, &ligne, bac, de_la_main).map_err(Echec::Mur)?;
    fs::remove_file(journal).map_err(sans_journal)?;
    commande.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let demande = protocole::demande(None, modele, fournisseur, &prix, &profil.plafond(), delai);
    let (ferme, liens) = (mur.ferme(), mur.liens());
    // Il ne reçoit pas la clé ; s'il la tient d'ailleurs et la montre, elle est à révoquer, et ce qu'il dit se montre
    // sans elle, pourvu qu'elle ait au moins douze signes ([`cles::traces_de`]).
    let cle = profil.cle_a_chercher();
    let (mut essai, mut sans_programme, mut cle_vue) = (Essai::default(), false, false);
    let mut constat = Constat { jamais_partie: true, ..Constat::default() };
    let jeu = match lancer(&mut commande) {
        Err(e) => Err(format!("cannot start its wall: {e}").into()),
        Ok(enfant) => {
            constat.jamais_partie = false;
            let mut partie = ecouter(enfant, echeance(delai), delai, Some(BORNE), cle);
            let jeu = partie.resultat(demande, &mut constat).and_then(|resultat| {
                essai = Essai { liens, ..Essai::lu(&resultat, cle) };
                // Sur sa ligne, le JSON peut échapper un signe de la clé.
                let dit = protocole::resultat(&resultat).unwrap_or_else(|erreur| erreur);
                let versions = protocole::versions_de_l_agent(&resultat).into_iter().flatten();
                cle_vue =
                    iter::once(dit.as_str()).chain(versions).any(|dit| porte_une_trace(dit.as_bytes(), &fins_de(cle)));
                partie.rendre(&resultat, &mut constat)
            });
            cle_vue |= partie.cle_vue;
            sans_programme = partie.sans_programme;
            jeu
        }
    };
    let jeu = finir(jeu, mur);
    // Le filtre met les noms d'hôtes en minuscules.
    let mut hotes = Vec::new();
    let lus = demandes.read_to_end(&mut hotes);
    cle_vue |= porte_une_trace(&hotes, &traces_de(&cle.to_lowercase()));
    match sans_ses_restes(bac, jeu) {
        Ok(_) if cle_vue => Err(Echec::Cle("the agent forms, but the key is to be revoked".into())),
        Ok(_) => lus.map(|_| essai).map_err(sans_journal),
        Err(erreur) => {
            let raison = masquer(&erreur.texte(), cle);
            // Rien du conducteur n'a tourné : le mur est en cause, sauf d'un programme qui n'y est pas.
            if constat.jamais_partie && !sans_programme {
                return Err(Echec::Mur(raison));
            }
            if cle_vue && !constat.jamais_partie {
                return Err(Echec::Cle(raison));
            }
            Err(Echec::Conducteur(format!("{raison}\n{ferme}")))
        }
    }
}

impl Essai {
    /// Les versions que ce résultat dit, chacune sur une ligne et sans `cle` : le conducteur les écrit lui-même.
    pub(crate) fn lu(resultat: &Json, cle: &str) -> Essai {
        let sure = |version: &str| en_ligne(&masquer(version, cle));
        let [trouvee, essayee] = protocole::versions_de_l_agent(resultat).map(|version| version.map(sure));
        Essai { trouvee, essayee, liens: Vec::new() }
    }

    /// Ce qu'il faut dire avant une main : une version qui ne se dit pas, une autre que celle essayée, ou un lien sous
    /// `lecture`.
    pub(crate) fn surprend(&self) -> bool {
        let autre = self.essayee.is_some() && self.trouvee != self.essayee;
        self.trouvee.is_none() || autre || !self.liens.is_empty()
    }

    /// La version trouvée, puis celle essayée, telles que le fil les garde : 200 signes au plus chacune.
    pub(crate) fn versions(self) -> [Option<String>; 2] {
        [self.trouvee, self.essayee].map(|version| version.map(|version| version.chars().take(200).collect()))
    }
}

impl Display for Essai {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        // Courte, une fois comparée en entier.
        let courte = |version: &Option<String>| version.as_ref().map(|version| version.chars().take(60).collect());
        let [trouvee, essayee]: [Option<String>; 2] = [&self.trouvee, &self.essayee].map(courte);
        match (trouvee, essayee) {
            (Some(trouvee), Some(_)) if self.trouvee == self.essayee => {
                write!(f, "it finds version {trouvee} of its agent, the one it was tried with")
            }
            (Some(trouvee), Some(essayee)) => write!(
                f,
                "it finds version {trouvee} of its agent, which is not the one it was tried with ({essayee}): it may \
                 break"
            ),
            (Some(trouvee), None) => write!(f, "it finds version {trouvee} of its agent"),
            (None, _) => write!(f, "it does not say which version of its agent it finds"),
        }?;
        for (lien, reel) in &self.liens {
            let (lien, reel) = (lien.display(), reel.display());
            write!(
                f,
                ". `lecture` names {lien}, a path that goes through a link, to {reel}: the hand can replace this link, \
                 so nothing is sure of what goes through it once the agent has started. Name {reel} if the conductor \
                 finds its agent there, or install the agent at a path without a link"
            )?;
        }
        Ok(())
    }
}

/// Ce que le mur avait à dire de la main, ajouté à son erreur ; une main verte le reste, et ce qui n'a pas marché se
/// dit sur stderr, sans les chemins sautés.
fn finir(jeu: Result<String, ErreurMain>, mur: MurDeLaMain) -> Result<String, ErreurMain> {
    let (notes, dits) = (mur.notes(), mur.finir());
    match jeu {
        Ok(sortie) => {
            dits.iter().for_each(|dit| eprintln!("the hand's wall: {dit}"));
            Ok(sortie)
        }
        Err(erreur) => {
            // Les chemins sautés sous la première ligne : `lydite status` ne montre que la dernière.
            let complete = |texte: String| {
                let (tete, fin) =
                    texte.split_once('\n').map_or((texte.as_str(), None), |(tete, fin)| (tete, Some(fin)));
                let notes = notes.iter().map(String::as_str);
                let lignes = [tete].into_iter().chain(notes).chain(fin).chain(dits.iter().map(String::as_str));
                lignes.collect::<Vec<_>>().join("\n")
            };
            Err(match erreur {
                ErreurMain::Tuee(texte) => ErreurMain::Tuee(complete(texte)),
                ErreurMain::Autre(texte) => ErreurMain::Autre(complete(texte)),
            })
        }
    }
}

/// La ligne que la coquille du mur joue, et `copie`, le conducteur qu'elle lance, `options` après son chemin. Le
/// conducteur du profil est lu une fois, juste avant : il reçoit la clé, et doit être encore celui que l'humain a
/// accepté. Ce sont les octets comparés qui vont dans `copie`, sous le dossier de Lydite, et elle seule qui tourne, à
/// son propre chemin : le fichier du profil peut changer pendant que la main tourne, et un conducteur peut se relancer
/// par son chemin. Monter la copie à la place du fichier ne suffirait pas : le noyau défait un montage dont la machine
/// remplace le point.
fn conducteur_accepte(profil: &Profil, Copie(copie): &Copie, options: &str) -> Result<(String, PathBuf), Echec> {
    let Some((programme, conducteur, Some(accepte))) = profil.conducteur() else {
        return Err(Echec::Conducteur("hand: this profile has no accepted conductor".into()));
    };
    let nomme = |e: String| format!("hand: the conductor {} {e}", conducteur.display());
    let octets = octets_du_fichier(conducteur).map_err(|e| Echec::Conducteur(nomme(format!("cannot be read: {e}"))))?;
    if hex(&sha256(&octets)) != accepte {
        let change = "has changed since it was accepted: read it, then accept the profile again";
        return Err(Echec::Conducteur(nomme(change.into())));
    }
    // La copie est à Lydite, dans son dossier : ce qui l'empêche n'est pas du conducteur.
    let reel = fs::write(copie, &octets).and_then(|()| fs::canonicalize(copie));
    let reel = reel.map_err(|e| Echec::Mur(nomme(format!("is not copied to {}: {e}", copie.display()))))?;
    let Some(chemin) = reel.to_str() else {
        return Err(Echec::Mur(nomme(format!("is copied to a path that is not UTF-8: {}", reel.display()))));
    };
    // Le programme se cherche avant la marque : absent du mur, ou là sans pouvoir se lancer, la main n'est pas partie.
    // `command -v` seul n'y suffit pas : `dash` y rend un fichier sans droit d'exécution, un dossier, un mot à lui.
    // raccourci : un programme à qui il manque une bibliothèque que le mur ferme part, échoue, et vaut son plafond ;
    // l'essai à blanc le dit avant la première main ; monter (le lancer pour voir) si une main se perd ainsi
    // `printf`, car l'`echo` de `dash` lit les barres inverses de ce qu'on lui donne.
    let (programme, absent) =
        (citer(programme), citer(&format!("{programme} is not in the wall, or is no program there")));
    let ligne = format!(
        "p=$(command -v {programme}); case \"$p\" in /*) [ -f \"$p\" ] && [ -x \"$p\" ] ;; *) false ;; esac || \
         {{ echo '{SANS_PROGRAMME}'; printf '%s\\n' {absent} >&2; exit 127; }}; \
         echo '{PARTIE}' && exec {programme} -I {}{options}",
        citer(chemin)
    );
    Ok((ligne, reel))
}

/// Ce texte en un seul mot pour `sh`.
fn citer(texte: &str) -> String {
    format!("'{}'", texte.replace('\'', r"'\''"))
}

impl Partie {
    /// Écrit la demande sur l'entrée du conducteur, la ferme, puis attend sa ligne `result`. Une sortie finie sans la
    /// marque [`PARTIE`] est celle d'un mur qui ne s'est pas formé, ou d'un programme qui n'y est pas : la main n'est
    /// jamais partie, et ne coûte rien.
    fn resultat(&mut self, demande: String, constat: &mut Constat) -> Result<Json, ErreurMain> {
        if let Some(entree) = self.entree.take() {
            let _ = entree.send(demande);
        }
        let mut partie = false;
        loop {
            match self.ligne(self.fin) {
                Ok(Some(ligne)) => match protocole::lire_ligne(ligne.trim_ascii_end()) {
                    // Même sans la marque : un résultat ne vient que de la main.
                    Ok(Ligne::Resultat(resultat)) => return Ok(resultat),
                    _ => {
                        partie |= ligne.trim_ascii_end() == PARTIE.as_bytes();
                        self.sans_programme |= ligne.trim_ascii_end() == SANS_PROGRAMME.as_bytes();
                    }
                },
                Ok(None) => {
                    let statut = self.statut()?;
                    constat.jamais_partie = !partie;
                    let quoi = if partie { "no result" } else { "its wall did not start it" };
                    return Err(format!("hand: {quoi} ({statut})\n{}", self.queue(&self.erreurs())).into());
                }
                Err(Echue) => return Err(self.temps_depasse()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::panic::{AssertUnwindSafe, catch_unwind};

    #[test]
    fn la_copie_s_efface_meme_d_une_main_qui_panique() {
        let chemin = std::env::temp_dir().join(format!("lydite-copie-{}.conducteur", std::process::id()));
        let main = || {
            let _copie = Copie(chemin.clone());
            fs::write(&chemin, "x").unwrap();
            panic!("boum");
        };
        assert!(catch_unwind(AssertUnwindSafe(main)).is_err());
        assert!(!chemin.exists());
    }
}
