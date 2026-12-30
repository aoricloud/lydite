use std::env;
use std::ffi::OsStr;
use std::process::ExitCode;

fn main() -> ExitCode {
    for (nom, valeur) in env::vars_os() {
        if nomme_un_descripteur(&nom, &valeur) {
            // SAFETY : c'est la première chose que fait Lydite. Aucun autre fil d'exécution n'existe encore, qui
            // lirait ou changerait l'environnement en même temps ; `vars_os` en a déjà rendu une copie.
            unsafe { env::remove_var(nom) };
        }
    }
    lydite::principal()
}

/// Cette variable désigne-t-elle par son numéro un fichier que Lydite a reçu ouvert ? Il se ferme pour ce que Lydite
/// lance, dès la première main, preuve ou filtre (`lancer`, dans processus.rs) : git redonnerait ce numéro à un de ses
/// propres fichiers et y écrirait sa trace, dans l'index ou une branche, et node pourrait finir en erreur (code 134, vu
/// avec la 20.19.2 et le numéro 3, celui que Node donne d'ordinaire). Lydite s'en défait donc avant de lancer quoi que
/// ce soit, et aucun programme ne la reçoit : ni ses propres `git` et `gh`, ni la main, ni la preuve.
/// - Git : toute variable `GIT_TRACE*`, `GIT_TRACE2*` comprises, qui vaut un seul chiffre de 3 à 9, comme il le lit. 0,
///   1, 2, `true` et un chemin passent.
/// - Node : le canal de messages avec le programme qui l'a lancé, et la façon de les écrire, quel que soit leur numéro.
///
/// La casse ne compte pas : l'environnement de Windows l'ignore. La règle y vaut aussi : la bibliothèque standard
/// n'y transmet à un programme lancé que les numéros 0, 1 et 2 (une poignée héritable passe, mais sans numéro), et
/// tout autre y est donc déjà libre pour un fichier de git.
// raccourci : deux comptes de git, de 3 à 9, partent aussi, sans être des numéros : `GIT_TRACE2_EVENT_NESTING` (la
// trace est alors moins profonde) et `GIT_TRACE2_MAX_FILES` (le dossier des traces n'a plus de plafond) ; monter si
// quelqu'un s'en sert avec Lydite
fn nomme_un_descripteur(nom: &OsStr, valeur: &OsStr) -> bool {
    let nom = nom.to_string_lossy().to_ascii_uppercase();
    (nom.starts_with("GIT_TRACE") && matches!(valeur.as_encoded_bytes(), [b'3'..=b'9']))
        || ["NODE_CHANNEL_FD", "NODE_CHANNEL_SERIALIZATION_MODE"].contains(&nom.as_str())
}

#[cfg(test)]
mod tests {
    use super::nomme_un_descripteur;

    #[test]
    fn seule_une_variable_qui_nomme_un_descripteur_part() {
        for (nom, valeur, part) in [
            ("GIT_TRACE", "3", true),
            ("GIT_TRACE", "6", true),
            ("GIT_TRACE", "7", true),
            ("GIT_TRACE", "9", true),
            ("GIT_TRACE_PACK_ACCESS", "3", true),
            ("GIT_TRACE2", "4", true),
            ("GIT_TRACE2_EVENT", "5", true),
            ("GIT_TRACE2_EVENT_NESTING", "5", true),
            ("git_trace", "5", true),
            ("NODE_CHANNEL_FD", "3", true),
            ("NODE_CHANNEL_FD", "21", true),
            ("NODE_CHANNEL_SERIALIZATION_MODE", "json", true),
            ("GIT_TRACE", "0", false),
            ("GIT_TRACE", "1", false),
            ("GIT_TRACE", "2", false),
            ("GIT_TRACE", "10", false),
            ("GIT_TRACE", "33", false),
            ("GIT_TRACE", "03", false),
            ("GIT_TRACE", "", false),
            ("GIT_TRACE", "true", false),
            ("GIT_TRACE", "/tmp/5", false),
            ("GIT_DIR", "5", false),
            ("MA_GIT_TRACE", "5", false),
            ("NODE_OPTIONS", "3", false),
        ] {
            assert_eq!(nomme_un_descripteur(nom.as_ref(), valeur.as_ref()), part, "{nom}={valeur}");
        }
    }
}
