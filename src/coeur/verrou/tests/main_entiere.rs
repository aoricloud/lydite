//! Le verrou d'une main entière, sur les deux machines, par la table et l'interprète des essais d'à côté : la même
//! table, trois appels refusés de plus, les paires de sockets qui ne sont pas liées, et rien d'autre.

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
fn le_verrou_de_la_main_refuse_de_plus_le_trousseau_et_une_paire_sans_type() {
    for m in &MACHINES {
        let main =
            Programme::charger(&filtre_de_la_main(m.architecture)).unwrap_or_else(|e| panic!("{} : {e:?}", m.nom));
        assert_eq!(ecarts(&main, &table(m)), Vec::<String>::new(), "{}", m.nom);
        let preuve = charger_filtre(m);
        // Chaque numéro d'appel, connu ou non : les deux verrous ne diffèrent que sur ces trois-là, et sur une paire de
        // sockets, dont le type vaut ici zéro.
        let differents: Vec<u32> =
            (0..600).filter(|&n| verdict(&main, m, n, [0; 6]) != verdict(&preuve, m, n, [0; 6])).collect();
        let mut attendus = trousseau(m).map(|(_, numero)| numero).to_vec();
        attendus.push(m.socketpair);
        attendus.sort_unstable();
        assert_eq!(differents, attendus, "{}", m.nom);
        for (nom, numero) in trousseau(m) {
            // Quels que soient les arguments : le premier n'y est pas une famille de socket.
            for arguments in [[0; 6], [1; 6], [u64::MAX; 6]] {
                assert_eq!(verdict(&main, m, numero, arguments), EPERM, "{} : {nom}", m.nom);
                assert_eq!(verdict(&preuve, m, numero, arguments), PERMIS, "{} : {nom}, sous la preuve", m.nom);
            }
        }
    }
}

/// Une paire en datagrammes se rattache après coup à tout socket dont le chemin se voit ; une paire en flux ou en
/// paquets reste liée à l'autre bout. `SOCK_RAW` vaut, pour `AF_UNIX`, un datagramme.
#[test]
fn une_paire_de_sockets_ne_passe_que_liee() {
    const CLOEXEC: u64 = 0x8_0000;
    const NONBLOCK: u64 = 0x800;
    for m in &MACHINES {
        let main = Programme::charger(&filtre_de_la_main(m.architecture)).unwrap();
        let preuve = charger_filtre(m);
        // Le type est le second argument, un `int` : ses quatre bits bas le disent, les autres sont des drapeaux.
        for (genre, attendu) in
            [(0, EPERM), (1, PERMIS), (2, EPERM), (3, EPERM), (4, EPERM), (5, PERMIS), (6, EPERM), (10, EPERM)]
        {
            for drapeaux in [0, CLOEXEC, NONBLOCK, CLOEXEC | NONBLOCK, 0xFFFF_FFFF_0000_0000] {
                // Quelle que soit la famille : le noyau n'en connaît presque pas d'autre.
                for famille in [1, 2, 0xFFFF_FFFF_0000_0001] {
                    let arguments = [famille, genre | drapeaux, 0, 0, 0, 0];
                    let vu = verdict(&main, m, m.socketpair, arguments);
                    assert_eq!(vu, attendu, "{} : type {genre}, drapeaux {drapeaux:#x}", m.nom);
                    assert_eq!(verdict(&preuve, m, m.socketpair, arguments), PERMIS, "{} : sous la preuve", m.nom);
                }
            }
        }
        // `socket` garde sa règle : un datagramme vers le réseau du mur passe.
        assert_eq!(verdict(&main, m, m.socket, [2, 2, 0, 0, 0, 0]), PERMIS, "{}", m.nom);
    }
}
