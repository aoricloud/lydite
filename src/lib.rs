//! Kraken : la bibliothèque et la commande.
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

// Les `println!` et `eprintln!` de Kraken. Ceux de la bibliothèque standard paniquent quand plus personne ne lit la
// sortie (`| head`) : une vague déjà payée s'arrêterait avant sa relecture, son sceau et sa PR. Ici la ligne se perd et
// le reste se fait ; le fil et le code de sortie disent encore comment la vague finit. `plan`, `profile`, `accept`,
// `doctor`, `findings`, `skill`, l'accueil, l'aide et `--version` écrivent leur rendu par `commande::ecrire`, qui dit
// une écriture ratée. Sous `cfg(test)`, ceux de la bibliothèque standard restent, que `cargo test` capture.
// raccourci : une ligne de `lancer` ratée pour une autre cause (un disque plein) se perd aussi sans un mot ; monter
// vers un mot sur la sortie d'erreur si un programme lit ces lignes
#[cfg(not(test))]
macro_rules! println {
    ($($ligne:tt)*) => {{
        use std::io::Write as _;
        let _ = writeln!(std::io::stdout(), $($ligne)*);
    }};
}
#[cfg(not(test))]
macro_rules! eprintln {
    ($($ligne:tt)*) => {{
        use std::io::Write as _;
        let _ = writeln!(std::io::stderr(), $($ligne)*);
    }};
}

mod branchements {
    pub(crate) mod bac;
    pub(crate) mod claude;
    pub(crate) mod direct;
    pub(crate) mod dossier;
    pub(crate) mod git;
    pub(crate) mod github;
    pub(crate) mod muree;
    pub(crate) mod natif;
    pub(crate) mod processus;
    pub(crate) mod srt;
}

mod coeur {
    pub(crate) mod bail;
    pub(crate) mod cles;
    pub(crate) mod constats;
    pub(crate) mod empreinte;
    pub(crate) mod erreur;
    pub(crate) mod fil;
    pub(crate) mod json;
    pub(crate) mod lecons;
    pub(crate) mod memoire;
    pub(crate) mod natif;
    pub(crate) mod plan;
    pub(crate) mod profil;
    pub(crate) mod protocole;
    pub(crate) mod remarques;
    pub(crate) mod texte;
    pub(crate) mod verrou;
}

mod commande;
mod conduite {
    pub(crate) mod alarmes;
    pub(crate) mod assemblage;
    pub(crate) mod decoupage;
    pub(crate) mod heures;
    pub(crate) mod lancer;
    pub(crate) mod mener;
    pub(crate) mod publication;
    pub(crate) mod relecture;
    pub(crate) mod seuil;
    pub(crate) mod socle;
    pub(crate) mod tentative;
}
#[cfg(test)]
mod essais;

pub use commande::principal;
