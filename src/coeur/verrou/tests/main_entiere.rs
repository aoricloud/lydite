//! Le verrou d'une main entière, sur les deux machines, par la table et l'interprète des essais d'à côté : la même
//! table, trois appels refusés de plus, et rien d'autre.

use super::super::filtre_de_la_main;
use super::*;

/// `add_key`, `request_key` et `keyctl`, d'après les en-têtes du noyau.
fn trousseau(m: &Machine) -> [(&'static str, u32); 3] {
    match m.architecture {
        Architecture::X86_64 => [("add_key", 248), ("request_key", 249), ("keyctl", 250)],
        Architecture::Aarch64 => [("add_key", 217), ("request_key", 218), ("keyctl", 219)],
    }
}

/// Le verdict de ce programme sur cet appel de la machine `m`, ces arguments donnés.
fn verdict(programme: &Programme, m: &Machine, numero: u32, arguments: [u64; 6]) -> u32 {
    programme.jouer(&donnees(m.audit, numero, arguments)).unwrap_or_else(|defaut| panic!("{} : {defaut:?}", m.nom))
}

#[test]
fn le_verrou_de_la_main_est_celui_de_la_preuve_et_trois_refus_de_plus() {
    for m in &MACHINES {
        let main =
            Programme::charger(&filtre_de_la_main(m.architecture)).unwrap_or_else(|e| panic!("{} : {e:?}", m.nom));
        assert_eq!(ecarts(&main, &table(m)), Vec::<String>::new(), "{}", m.nom);
        let preuve = charger_filtre(m);
        // Chaque numéro d'appel, connu ou non : les deux verrous ne diffèrent que sur ces trois-là.
        let differents: Vec<u32> =
            (0..600).filter(|&n| verdict(&main, m, n, [0; 6]) != verdict(&preuve, m, n, [0; 6])).collect();
        assert_eq!(differents, trousseau(m).map(|(_, numero)| numero), "{}", m.nom);
        for (nom, numero) in trousseau(m) {
            // Quels que soient les arguments : le premier n'y est pas une famille de socket.
            for arguments in [[0; 6], [1; 6], [u64::MAX; 6]] {
                assert_eq!(verdict(&main, m, numero, arguments), EPERM, "{} : {nom}", m.nom);
                assert_eq!(verdict(&preuve, m, numero, arguments), PERMIS, "{} : {nom}, sous la preuve", m.nom);
            }
        }
    }
}
