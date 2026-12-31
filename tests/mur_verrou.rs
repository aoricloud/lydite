//! Le verrou d'une main entière (`sorte = commande`), à l'octet, lu au descripteur 9 par le second `bwrap` : celui de
//! la preuve d'une main Claude Code, et deux refus de plus, le trousseau de clés du noyau et une paire de sockets en
//! datagrammes. Écrit ici en entier, sans passer par le code qu'il juge. Celui d'une main Claude Code est figé par
//! `tests/temoin_claude.rs`.
#![cfg(unix)]

#[path = "bancs/mur_entier.rs"]
#[allow(dead_code)]
mod banc;

use banc::Banc;

/// Le verrou de la machine, une instruction de 8 octets par ligne : son code, ses deux sauts, sa constante. Les numéros
/// viennent des en-têtes du noyau (`asm/unistd_64.h` ; `asm-generic/unistd.h` pour aarch64).
#[cfg(target_arch = "x86_64")]
const VERROU: &[[u8; 8]] = &[
    [0x20, 0, 0, 0, 0x04, 0, 0, 0],     // charge l'architecture
    [0x15, 0, 0, 17, 0x3e, 0, 0, 0xc0], // une autre que x86_64 : tue
    [0x20, 0, 0, 0, 0, 0, 0, 0],        // charge le numéro d'appel
    [0x35, 0, 15, 0, 0, 0, 0, 0x40],    // un appel x32 : tue
    [0x15, 0, 15, 0, 0xa9, 0x01, 0, 0], // io_uring_setup : refuse
    [0x15, 0, 14, 0, 0xaa, 0x01, 0, 0], // io_uring_enter : refuse
    [0x15, 0, 13, 0, 0xab, 0x01, 0, 0], // io_uring_register : refuse
    [0x15, 0, 12, 0, 0xf8, 0, 0, 0],    // add_key, 248 : refuse
    [0x15, 0, 11, 0, 0xf9, 0, 0, 0],    // request_key, 249 : refuse
    [0x15, 0, 10, 0, 0xfa, 0, 0, 0],    // keyctl, 250 : refuse
    [0x15, 0, 0, 4, 0x35, 0, 0, 0],     // un autre appel que socketpair : passe au suivant
    [0x20, 0, 0, 0, 0x18, 0, 0, 0],     // charge le type de la paire
    [0x54, 0, 0, 0, 0x0f, 0, 0, 0],     // sans ses drapeaux
    [0x15, 0, 7, 0, 0x01, 0, 0, 0],     // SOCK_STREAM : permet
    [0x15, 0, 6, 5, 0x05, 0, 0, 0],     // SOCK_SEQPACKET : permet ; un autre : refuse
    [0x15, 0, 0, 5, 0x29, 0, 0, 0],     // un autre appel que socket : permet
    [0x20, 0, 0, 0, 0x10, 0, 0, 0],     // charge la famille du socket
    [0x15, 0, 2, 0, 0x01, 0, 0, 0],     // AF_UNIX : refuse
    [0x15, 0, 1, 2, 0x28, 0, 0, 0],     // AF_VSOCK : refuse ; une autre : permet
    [0x06, 0, 0, 0, 0, 0, 0, 0x80],     // tue le processus
    [0x06, 0, 0, 0, 0x01, 0, 0x05, 0],  // refuse, EPERM
    [0x06, 0, 0, 0, 0, 0, 0xff, 0x7f],  // permet
];
#[cfg(target_arch = "aarch64")]
const VERROU: &[[u8; 8]] = &[
    [0x20, 0, 0, 0, 0x04, 0, 0, 0],     // charge l'architecture
    [0x15, 0, 0, 16, 0xb7, 0, 0, 0xc0], // une autre qu'aarch64 : tue
    [0x20, 0, 0, 0, 0, 0, 0, 0],        // charge le numéro d'appel
    [0x15, 0, 15, 0, 0xa9, 0x01, 0, 0], // io_uring_setup : refuse
    [0x15, 0, 14, 0, 0xaa, 0x01, 0, 0], // io_uring_enter : refuse
    [0x15, 0, 13, 0, 0xab, 0x01, 0, 0], // io_uring_register : refuse
    [0x15, 0, 12, 0, 0xd9, 0, 0, 0],    // add_key, 217 : refuse
    [0x15, 0, 11, 0, 0xda, 0, 0, 0],    // request_key, 218 : refuse
    [0x15, 0, 10, 0, 0xdb, 0, 0, 0],    // keyctl, 219 : refuse
    [0x15, 0, 0, 4, 0xc7, 0, 0, 0],     // un autre appel que socketpair : passe au suivant
    [0x20, 0, 0, 0, 0x18, 0, 0, 0],     // charge le type de la paire
    [0x54, 0, 0, 0, 0x0f, 0, 0, 0],     // sans ses drapeaux
    [0x15, 0, 7, 0, 0x01, 0, 0, 0],     // SOCK_STREAM : permet
    [0x15, 0, 6, 5, 0x05, 0, 0, 0],     // SOCK_SEQPACKET : permet ; un autre : refuse
    [0x15, 0, 0, 5, 0xc6, 0, 0, 0],     // un autre appel que socket : permet
    [0x20, 0, 0, 0, 0x10, 0, 0, 0],     // charge la famille du socket
    [0x15, 0, 2, 0, 0x01, 0, 0, 0],     // AF_UNIX : refuse
    [0x15, 0, 1, 2, 0x28, 0, 0, 0],     // AF_VSOCK : refuse ; une autre : permet
    [0x06, 0, 0, 0, 0, 0, 0, 0x80],     // tue le processus
    [0x06, 0, 0, 0, 0x01, 0, 0x05, 0],  // refuse, EPERM
    [0x06, 0, 0, 0, 0, 0, 0xff, 0x7f],  // permet
];

#[test]
fn le_verrou_d_une_main_entiere_refuse_de_plus_le_trousseau_et_les_paires_en_datagrammes() {
    let banc = Banc::neuf();
    assert_eq!(banc.relever(&banc.entier("")).verrou, VERROU.concat());
    assert_eq!(
        banc.relever(&banc.entier("reseau = exemple.test\n")).verrou,
        VERROU.concat(),
        "le même avec un domaine"
    );
}

#[test]
fn le_verrou_d_une_main_claude_code_a_huit_instructions_de_moins() {
    let banc = Banc::neuf();
    let verrou = banc.relever(&banc.claude("")).verrou;
    assert_eq!(verrou.len(), (VERROU.len() - 8) * 8, "huit instructions de moins");
}
