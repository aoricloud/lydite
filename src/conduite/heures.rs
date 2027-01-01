//! Les heures d'une preuve : le rejeu de `srt.rs`, tel quel, l'heure de la machine lue juste avant, et le temps qu'il a
//! pris. Toute preuve que Kraken joue dans une vague passe par [`rejouer_a_l_heure`], et le fil en garde les heures
//! (`vague.preuve`) ; la mise en forme d'un plan et l'épreuve du mur, qui ne sont pas des preuves, n'y passent pas.

use std::path::Path;
use std::time::Instant;

use crate::branchements::srt::{FinDuRejeu, rejouer_et_finir};
use crate::coeur::cles::CleVue;
use crate::coeur::fil::{Heures, maintenant};
use crate::coeur::profil::Profil;

/// Un rejeu et ses heures : la fin de sa sortie avec elles, son issue, sa fin, et la clé vue.
pub(crate) type RejeuDate = (Option<(String, Heures)>, Result<(), String>, FinDuRejeu, CleVue);

/// Joue la preuve par [`rejouer_et_finir`] et rend, avec son issue, sa fin et la clé vue, la fin de sa sortie et ses
/// heures : les deux ensemble, ou `None` si la commande n'a pas pu partir. Les heures comprennent la préparation du mur
/// et, d'une preuve tuée du dehors, ses deux jeux.
pub(crate) fn rejouer_a_l_heure(profil: &Profil, commande: &str, bac: &Path, journal: &Path) -> RejeuDate {
    let (debut, depuis) = (maintenant(), Instant::now());
    let ((verif, issue), fin, vue) = rejouer_et_finir(profil, commande, bac, journal);
    let heures = Heures::de(debut, depuis.elapsed());
    (verif.map(|verif| (verif, heures)), issue, fin, vue)
}

#[cfg(test)]
mod tests;
