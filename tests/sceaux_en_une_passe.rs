//! `lydite status` vérifie tous les sceaux du fil en le hachant une fois : deux cents sceaux qui couvrent chacun tout
//! le fil ne coûtent pas deux cents fois le fil. Joué sur le binaire, sans git, sans `claude` et sans réseau.

use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

/// Les lignes du lest, d'un type que Lydite ne connaît pas, donc sautées sans un mot.
const LEST: usize = 256;
const SCEAUX: usize = 200;

/// La première ligne du lest, et tout le lest : leurs octets, et leur SHA-256, que `sha256sum` donne sur le fil d'un
/// essai coupé à cette longueur (`head -c <octets> fil.jsonl | sha256sum`).
const UNE_LIGNE: (usize, &str) = (1_040, "cec66cb3d911c2a4854ab27c97eaef2be191bc09188493903393caae674ced89");
const TOUT: (usize, &str) = (266_644, "de9e57f5d59c3e01ab30fee66f395926104ecaea569dbf6c5c1f82ef182e871a");

/// Une ligne du fil au `seq` donné, finie par `\n`.
fn ligne(seq: usize, corps: &str) -> String {
    format!(
        "{{\"v\":2,\"seance\":\"s\",\"seq\":{seq},\"instant\":\"2026-12-24T00:00:00.000Z\",\"origine\":\"humain\",\
         \"origine_foi\":\"declare\",{corps}}}\n"
    )
}

/// Le fil : son lest, puis ses sceaux, qui couvrent chacun `couvert` ; le dernier couvre tout le lest.
fn fil(couvert: (usize, &str)) -> String {
    let lest = format!(r#""type":"essai.lest","texte":"{}""#, "x".repeat(900));
    let mut fil: String = (1..=LEST).map(|seq| ligne(seq, &lest)).collect();
    assert_eq!((fil.find('\n').unwrap() + 1, fil.len()), (UNE_LIGNE.0, TOUT.0));
    for rang in 1..=SCEAUX {
        let (octets, empreinte) = if rang == SCEAUX { TOUT } else { couvert };
        let sceau = format!(r#""type":"vague.sceau","vague":"1000_7_0","octets":{octets},"empreinte":"{empreinte}""#);
        fil += &ligne(LEST + rang, &sceau);
    }
    fil
}

/// Le temps de `lydite status` sur ce fil, dont tous les sceaux tiennent.
fn temps(dossier: &Path, fil: &str) -> Duration {
    fs::write(dossier.join("fil.jsonl"), fil).unwrap();
    let depart = Instant::now();
    let sortie =
        Command::new(env!("CARGO_BIN_EXE_lydite")).arg("status").env("LYDITE_DOSSIER", dossier).output().unwrap();
    let mis = depart.elapsed();
    let erreur = String::from_utf8_lossy(&sortie.stderr);
    assert_eq!((sortie.status.code(), &*erreur), (Some(0), ""), "chaque sceau tient");
    mis
}

#[test]
fn deux_cents_sceaux_de_tout_le_fil_ne_coutent_pas_deux_cents_fois_le_fil() {
    let dossier = std::env::temp_dir().join(format!("lydite-sceaux-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dossier);
    fs::create_dir_all(&dossier).unwrap();
    // Deux fils de même taille, de mêmes lignes et du même nombre de sceaux : seul change ce que les sceaux couvrent.
    // Hachés un à un, l'un fait passer deux cents fois le lest au SHA-256, l'autre une fois. En une passe, les deux se
    // valent. L'essai laisse un rapport de dix, trois fois : une machine chargée ne le fait pas rougir.
    let (courts, longs) = (fil(UNE_LIGNE), fil(TOUT));
    let mesures: Vec<(Duration, Duration)> =
        (0..3).map(|_| (temps(&dossier, &courts), temps(&dossier, &longs))).collect();
    assert!(
        mesures.iter().any(|(courts, longs)| *longs < *courts * 10),
        "les sceaux du fil se hachent un à un ; sceaux courts, puis longs : {mesures:?}"
    );
    let _ = fs::remove_dir_all(&dossier);
}
