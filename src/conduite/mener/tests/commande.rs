//! Ce que le découpage refuse encore lui-même à un profil `sorte = commande`, que `preparer` a déjà refusé
//! (`tests/porte.rs`) : un objectif, et une issue, qui passe par le même geste.

use super::*;
use crate::coeur::profil;

#[test]
fn une_commande_ne_decoupe_ni_un_objectif_ni_une_issue() {
    let racine = racine("decoupage-commande");
    // Aucun dépôt à ce chemin : un geste que rien ne refuse avant s'y arrête, et aucune main ne part.
    let absent = racine.join("absent");
    let conducteur = if cfg!(windows) { r"C:\conducteur.py" } else { "/conducteur.py" };
    let commande = format!(
        "sorte = commande\nprogramme = python\nconducteur = {conducteur}\napi = https://api.exemple.test\n\
         cle = CLE_ESSAI\nmodele = m\nprix = m 1 2\nplafond = 1\nmur = natif\n"
    );
    let decouper = |texte: &str, issue: Option<u64>| {
        let profil = profil::lire("essai", texte, None, None).unwrap();
        let (gh, ci) = (OsStr::new("gh-absent"), (Duration::ZERO, Duration::ZERO));
        let lieu = Lieu { profil: &profil, depot: &absent, dossier: &racine, gh, personnel: None, ci };
        let options = Options {
            profil: "essai".into(),
            objectif: "o".into(),
            n: 1,
            verifier: Some("exit 0".into()),
            depot: None,
            decouper: true,
            observer: true,
            pr: None,
            issue,
            seuil: None,
        };
        decouper_cmd(&lieu, &options).unwrap_err()
    };
    for (issue, ailleurs) in [(None, Code::DepotIntrouvable), (Some(5), Code::DistantIllisible)] {
        let refus = decouper(&commande, issue);
        assert_eq!(refus.code.numero(), 6042, "{refus}");
        assert!(refus.preuve.starts_with("the profile essai is of the kind `commande`"), "{refus}");
        // Ce que la personne fait à la place, mot pour mot.
        assert_eq!(
            refus.correction,
            "This kind of hand takes no --split, hence no --issue. Describe the work in a plan file and launch it with \
             --plan <file>, or use a profile whose hands are Claude Code. This version still starts no hand of the \
             kind `commande` (6042)."
        );
        // Sous un profil Claude Code, le même geste va jusqu'au dépôt.
        assert_eq!(decouper("sorte = claude\nmur = natif\n", issue).code, ailleurs);
    }
    let _ = fs::remove_dir_all(&racine);
}
