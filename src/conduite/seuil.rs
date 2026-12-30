//! Le plafond d'un lancement (`launch … --ceiling <dollars> --review-reserve <dollars>`).
// Ce module ne tient encore rien : les essais qui le suivent le montrent.

use std::path::Path;

use crate::coeur::erreur::Refus;
use crate::coeur::profil::Profil;

/// Ce que `--ceiling` et `--review-reserve` demandent, en micro-dollars.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Seuil {
    pub(crate) plafond: u64,
    pub(crate) reserve: u64,
}

pub(crate) fn fixer(_dossier: &Path, _profil: &Profil, _nom: &str, _seuil: Seuil) -> Result<(), Refus> {
    Ok(())
}

/// Le compte du lancement de `dossier` : ce qui est dépensé, puis les parts des mains en route.
#[cfg(test)]
pub(crate) fn compte(_dossier: &Path) -> (u64, u64) {
    (0, 0)
}
