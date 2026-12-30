//! La main murée : une main qui n'est pas Claude Code (`sorte = commande`), que Lydite lance tout entière dans son mur
//! natif ([`crate::branchements::natif`]), le même que celui de sa preuve, plus l'hôte de son modèle et la copie de son
//! conducteur, par un chemin que rien n'y change.
//!
//! Lydite n'y lance qu'un script, le conducteur du profil, par `<programme> -I <conducteur>`, d'une copie des
//! octets que l'humain a acceptés ([`conducteur_accepte`]) : `-I` garde Python de charger un fichier du bac. Il lui
//! écrit une ligne sur son entrée, sa demande ([`protocole::demande`]), qui porte la clé, puis la ferme ; la clé n'est
//! ni dans une variable, ni dans un argument, ni dans un fichier. Il lit ensuite la ligne `result` que Claude Code
//! écrit aussi ([`Partie::rendre`]) : tout le reste de la sortie s'ignore. Rien de ce que la main dit n'est cru
//! au-delà.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use crate::branchements::claude::{Borne, Echue, ErreurMain, Partie, ecouter, path_de_lydite, sans_ses_restes};
use crate::branchements::dossier::octets_du_fichier;
use crate::branchements::natif::{DeLaMain, MurDeLaMain, murer};
use crate::branchements::processus::{echeance, lancer};
use crate::coeur::empreinte::{hex, sha256};
use crate::coeur::erreur::entete_et_queue;
use crate::coeur::profil::Profil;
use crate::coeur::protocole::{self, Constat, Ligne};

/// Ce que Lydite garde de la main : la marque de son départ, son résultat, et la fin de ses erreurs.
const BORNE: Borne = Borne { octets: 4 << 20, utile, lignes: 2 };

/// La ligne que la coquille du mur écrit sur la sortie de la main, juste avant de lui céder la place : sans elle, rien
/// de la main n'a tourné.
const PARTIE: &str = "lydite: the hand starts";

/// Une ligne que Lydite lit : la marque du départ, ou le résultat.
fn utile(ligne: &[u8]) -> bool {
    let ligne = ligne.trim_ascii_end();
    ligne == PARTIE.as_bytes() || matches!(protocole::lire_ligne(ligne), Ok(Ligne::Resultat(_)))
}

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
/// filtre réseau, à elle seule, et la copie de son conducteur se pose à côté, le temps qu'elle tourne. Rend son
/// constat, toujours : `jamais_partie` tant que rien n'a été lancé, et son compte ensuite, même perdu. Son dossier
/// temporaire, où un agent range son état, s'efface dès qu'elle est lue.
pub(crate) fn jouer(
    profil: &Profil,
    bac: &Path,
    consigne: &str,
    modele: &str,
    kraken: bool,
    reseau: PathBuf,
) -> (Constat, Result<String, ErreurMain>) {
    let mut constat = Constat { jamais_partie: true, ..Constat::default() };
    let jeu = mener(profil, bac, consigne, modele, kraken, reseau, &mut constat);
    (constat, sans_ses_restes(bac, jeu))
}

fn mener(
    profil: &Profil,
    bac: &Path,
    consigne: &str,
    modele: &str,
    kraken: bool,
    journal: PathBuf,
    constat: &mut Constat,
) -> Result<String, ErreurMain> {
    let (delai, fin) = (profil.delai_main(), echeance(profil.delai_main()));
    let (Some(fournisseur), Some(prix)) = (profil.fournisseur(), profil.prix(modele)) else {
        return Err(format!("hand: no key, or no price for the model {modele}: it does not start").into());
    };
    let path = if kraken { Some(path_de_lydite()?) } else { None };
    let copie = Copie(journal.with_extension("conducteur"));
    let (ligne, conducteur) = conducteur_accepte(profil, &copie)?;
    let (mur, mut commande) =
        murer(profil, &ligne, bac, DeLaMain { journal, conducteur }).map_err(|e| format!("hand: {e}"))?;
    if let Some(path) = path {
        commande.env("PATH", path);
    }
    commande.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    // Elle porte la clé : formée au dernier moment, elle ne va que sur l'entrée du conducteur.
    let demande = protocole::demande(consigne, modele, fournisseur, &prix, &profil.plafond());
    let jeu = match lancer(&mut commande) {
        Err(e) => Err(format!("hand: cannot start its wall: {e}").into()),
        Ok(enfant) => {
            constat.jamais_partie = false;
            ecouter(enfant, fin, delai, Some(BORNE)).repondre(demande, constat)
        }
    };
    finir(jeu, mur)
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

/// La ligne que la coquille du mur joue, et `copie`, le conducteur qu'elle lance. Le conducteur du profil est lu une
/// fois, juste avant : il reçoit la clé, et doit être encore celui que l'humain a accepté. Ce sont les octets comparés
/// qui vont dans `copie`, sous le dossier de Lydite, et elle seule qui tourne, à son propre chemin : le fichier du
/// profil peut changer pendant que la main tourne, et un conducteur peut se relancer par son chemin. Monter la copie à
/// la place du fichier ne suffirait pas : le noyau défait un montage dont la machine remplace le point.
fn conducteur_accepte(profil: &Profil, Copie(copie): &Copie) -> Result<(String, PathBuf), String> {
    let Some((programme, conducteur, Some(accepte))) = profil.conducteur() else {
        return Err("hand: this profile has no accepted conductor".into());
    };
    let nomme = |e: String| format!("hand: the conductor {} {e}", conducteur.display());
    let octets = octets_du_fichier(conducteur).map_err(|e| nomme(format!("cannot be read: {e}")))?;
    if hex(&sha256(&octets)) != accepte {
        return Err(nomme("has changed since it was accepted: read it, then accept the profile again".into()));
    }
    let reel = fs::write(copie, &octets).and_then(|()| fs::canonicalize(copie));
    let reel = reel.map_err(|e| nomme(format!("is not copied to {}: {e}", copie.display())))?;
    let Some(chemin) = reel.to_str() else {
        return Err(nomme(format!("is copied to a path that is not UTF-8: {}", reel.display())));
    };
    // Le programme se cherche avant la marque : absent du mur, la main n'est pas partie.
    let programme = citer(programme);
    let ligne = format!(
        "command -v {programme} > /dev/null || {{ echo {programme}' is not in the wall' >&2; exit 127; }}; \
         echo '{PARTIE}' && exec {programme} -I {}",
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
    fn repondre(&mut self, demande: String, constat: &mut Constat) -> Result<String, ErreurMain> {
        if let Some(entree) = self.entree.take() {
            let _ = entree.send(demande);
        }
        let mut partie = false;
        loop {
            match self.ligne(self.fin) {
                Ok(Some(ligne)) => match protocole::lire_ligne(ligne.trim_ascii_end()) {
                    // Même sans la marque : un résultat ne vient que de la main.
                    Ok(Ligne::Resultat(resultat)) => return self.rendre(&resultat, constat),
                    _ => partie |= ligne.trim_ascii_end() == PARTIE.as_bytes(),
                },
                Ok(None) => {
                    let statut = self.statut()?;
                    constat.jamais_partie = !partie;
                    let quoi = if partie { "no result" } else { "its wall did not start it" };
                    return Err(entete_et_queue(&format!("hand: {quoi} ({statut})"), &self.erreurs()).into());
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
