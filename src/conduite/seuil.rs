//! Le plafond d'un lancement (`launch … --ceiling <dollars> --review-reserve <dollars>`) : ce que ses mains peuvent
//! dépenser ensemble, dont une réserve que seule une relecture prend.
//!
//! Une main part si ce que le lancement a compté, plus la part de chaque main en route, plus la sienne, tient sous le
//! plafond moins la réserve, ou, pour un relecteur, sous le plafond. Sa part est le `plafond` de son profil
//! ([`Profil::plancher`]) : ce qu'elle peut dépenser au plus, tant que Claude Code le tient. Elle est retenue du départ
//! de la main ([`partir`]) à la réception de son message, puis remplacée par ce que la main a coûté ([`rendre`]). Un
//! dépassement reste possible : une main peut passer son propre `plafond`, que Claude Code tient sur son estimation.
//!
//! Le compte vit dans le processus, par dossier d'état, comme le dossier tenu (`dossier::tenir`) : un lancement ouvre
//! plusieurs vagues (découpage, plan, relecture, correction, relance de la CI), et chacune trouve le même sans qu'on
//! le lui passe. Il part de zéro à chaque lancement, et ne se relit ni du fil ni du direct. Sans plafond fixé, il n'y a
//! pas de compte, et rien ici ne retient une main.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use crate::coeur::erreur::{Code, Refus};
use crate::coeur::profil::Profil;

/// Ce que `--ceiling` et `--review-reserve` demandent, en micro-dollars.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Seuil {
    pub(crate) plafond: u64,
    pub(crate) reserve: u64,
}

/// Le compte d'un lancement : ce que ses mains finies ont coûté, et les parts des mains en route, en micro-dollars.
struct Compte {
    seuil: Seuil,
    depense: u64,
    en_route: u64,
    /// Le plafond est déjà au fil ([`a_noter`]).
    note: bool,
}

/// Le compte du lancement de chaque dossier où ce processus en a fixé un.
static COMPTES: Mutex<Vec<(PathBuf, Compte)>> = Mutex::new(Vec::new());

/// Le geste sur le compte du lancement de `dossier` ; `None` sans plafond fixé.
fn sur<R>(dossier: &Path, geste: impl FnOnce(&mut Compte) -> R) -> Option<R> {
    let mut comptes = COMPTES.lock().unwrap_or_else(PoisonError::into_inner);
    comptes.iter_mut().find(|(tenu, _)| tenu == dossier).map(|(_, compte)| geste(compte))
}

/// Fixe le plafond du lancement de `dossier`, sous le profil `profil` de nom `nom`, et met son compte à zéro. Un
/// plafond qui ne peut pas marcher est le refus 6044 : la réserve tient une relecture, donc une part, et le reste tient
/// au moins une autre main, deux si le lancement `decoupe` puis joue un plan : un découpeur qui ne laisserait rien à
/// une tâche serait payé pour rien.
pub(crate) fn fixer(dossier: &Path, profil: &Profil, nom: &str, seuil: Seuil, decoupe: bool) -> Result<(), Refus> {
    let (part, Seuil { plafond, reserve }) = (profil.plancher(), seuil);
    let (hors_reserve, qui) = if decoupe {
        (part.saturating_mul(2), "the hand that splits the work and the one of a task")
    } else {
        (part, "one other hand")
    };
    if reserve < part || plafond.saturating_sub(reserve) < hors_reserve {
        let preuve = format!(
            "--ceiling is {} and --review-reserve {}, and a hand of the profile {nom} may spend {}, its `plafond`",
            dollars(plafond),
            dollars(reserve),
            dollars(part)
        );
        let correction = format!(
            "The reserve holds one attempt of a review: at least {}. The ceiling holds the reserve and {qui}: at \
             least {} more than the reserve. The least is `--ceiling {} --review-reserve {}`. For less, launch \
             under a profile with a lower `plafond`, which you accept yourself (lydite accept <profile>).",
            montant(part),
            montant(hors_reserve),
            montant(part.saturating_add(hors_reserve)),
            montant(part)
        );
        return Err(Refus::new(Code::PlafondTropBas, preuve, correction));
    }
    let mut comptes = COMPTES.lock().unwrap_or_else(PoisonError::into_inner);
    comptes.retain(|(tenu, _)| tenu != dossier);
    comptes.push((dossier.to_path_buf(), Compte { seuil, depense: 0, en_route: 0, note: false }));
    Ok(())
}

/// Le plafond du lancement de `dossier`, que sa première vague note au fil : rendu une seule fois.
pub(crate) fn a_noter(dossier: &Path) -> Option<Seuil> {
    sur(dossier, |compte| (!std::mem::replace(&mut compte.note, true)).then_some(compte.seuil)).flatten()
}

/// Une main de part `part` a-t-elle la place de partir ? Sinon, ce qui lui manque, pour le refus 7027. Seule une
/// `relecture` prend la réserve.
pub(crate) fn place(dossier: &Path, relecture: bool, part: u64) -> Result<(), String> {
    let place = sur(dossier, |&mut Compte { seuil: Seuil { plafond, reserve }, depense, en_route, .. }| {
        let borne = if relecture { plafond } else { plafond.saturating_sub(reserve) };
        if depense.saturating_add(en_route).saturating_add(part) <= borne {
            return Ok(());
        }
        let garde =
            if relecture { String::new() } else { format!(", whose last {} are kept for a review", dollars(reserve)) };
        Err(format!(
            "this launch has counted {}, a hand may spend {}, and the ceiling is {}{garde}",
            dollars(depense),
            dollars(part),
            dollars(plafond)
        ))
    });
    place.unwrap_or(Ok(()))
}

/// Une main part : sa part est retenue jusqu'à [`rendre`].
pub(crate) fn partir(dossier: &Path, part: u64) {
    sur(dossier, |compte| compte.en_route = compte.en_route.saturating_add(part));
}

/// Une main partie a rendu son message : elle rend sa part, et `cout` se compte.
pub(crate) fn rendre(dossier: &Path, part: u64, cout: u64) {
    sur(dossier, |compte| {
        compte.en_route = compte.en_route.saturating_sub(part);
        compte.depense = compte.depense.saturating_add(cout);
    });
}

/// Un montant en dollars et centimes, arrondi au centime supérieur : une dépense ne se dit pas plus basse qu'elle ne
/// l'est.
fn dollars(micro_dollars: u64) -> String {
    format!("${}", montant(micro_dollars))
}

/// Le même montant sans son signe, tel que `--ceiling` le lit : une coquille prendrait `$40` pour une variable.
fn montant(micro_dollars: u64) -> String {
    let centimes = micro_dollars.div_ceil(10_000);
    format!("{}.{:02}", centimes / 100, centimes % 100)
}

/// Le compte du lancement de `dossier` : ce qui est dépensé, puis les parts des mains en route.
#[cfg(test)]
pub(crate) fn compte(dossier: &Path) -> (u64, u64) {
    sur(dossier, |compte| (compte.depense, compte.en_route)).unwrap_or_default()
}
