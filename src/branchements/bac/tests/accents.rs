//! Un chemin accentué sous `.claude/` : git le met entre guillemets, ses octets en octal, sauf sous `-z`. La main qui
//! l'a touché est refusée sous le nom que l'humain connaît, et une butée du mur à ce nom reste une butée.

use super::*;

#[test]
fn un_chemin_accentue_sous_claude_se_nomme_tel_quel_a_chacun_des_quatre_gestes() {
    let (depot, kraken) = (depot("accents"), neuf("accents-lydite"));
    ecrire(&depot, ".claude/règles/à garder.md", "x");
    commit(&depot);
    // Le suivi, modifié ou effacé.
    let suivi = ".claude/règles/à garder.md";
    touche(&depot, &kraken, |bac| ecrire(bac, suivi, "y"), &[suivi]);
    touche(&depot, &kraken, |bac| fs::remove_file(bac.join(suivi)).unwrap(), &[suivi]);
    // Deux commits, puis leur retrait : seul `git log` les dit, chaque nom à part.
    let commite_puis_ote = |bac: &Path| {
        for noms in [&["sous/.claude/été.md", ".claude/naïf.md"][..], &[".claude/œuvre.md"]] {
            noms.iter().for_each(|nom| ecrire(bac, nom, "x"));
            commit(bac);
        }
        for nom in ["sous/.claude/été.md", ".claude/naïf.md", ".claude/œuvre.md"] {
            fs::remove_file(bac.join(nom)).unwrap();
        }
        commit(bac);
    };
    let vus = [".claude/naïf.md", ".claude/œuvre.md", "sous/.claude/été.md"];
    touche(&depot, &kraken, commite_puis_ote, &vus);
    // Le non suivi, deux à la fois.
    let non_suivi = |bac: &Path| ["é", "è"].iter().for_each(|nom| ecrire(bac, &format!(".claude/{nom}.md"), "x"));
    touche(&depot, &kraken, non_suivi, &[".claude/è.md", ".claude/é.md"]);
    // L'index seul : stagé, puis effacé du bac.
    let stage_puis_efface = |bac: &Path| {
        ecrire(bac, ".claude/clé.json", "{}");
        git(bac, &["add", "-f", "--", ".claude/clé.json"]);
        fs::remove_file(bac.join(".claude/clé.json")).unwrap();
    };
    touche(&depot, &kraken, stage_puis_efface, &[".claude/clé.json"]);
    // Un nom à retour de ligne ne s'y lit pas comme deux. Windows n'en a pas.
    #[cfg(unix)]
    touche(&depot, &kraken, |bac| ecrire(bac, ".claude/a\nb", "x"), &[".claude/a\\nb"]);
    let _ = fs::remove_dir_all(&depot);
    let _ = fs::remove_dir_all(&kraken);
}

#[test]
fn une_butee_du_mur_a_un_nom_accentue_n_est_pas_le_geste_de_la_main() {
    let (depot, kraken) = (depot("accents-butee"), neuf("accents-butee-lydite"));
    let (bac, depart) = pose(&depot, &kraken);
    butee(&bac, ".claude/réglages.json");
    butee(&bac, ".claude/à lire.md");
    assert_eq!(sans_claude(&bac, &depart), Ok(()));
    // La même, avec un octet : la main y a écrit.
    let avec_octet = |bac: &Path| {
        ecrire(bac, ".claude/réglages.json", "x");
        regler_ecriture(&bac.join(".claude/réglages.json"), false);
    };
    touche(&depot, &kraken, avec_octet, &[".claude/réglages.json"]);
    let _ = fs::remove_dir_all(&depot);
    let _ = fs::remove_dir_all(&kraken);
}

/// Deux noms que la lecture de git rend pareils : l'un n'est pas de l'UTF-8, l'autre porte le signe qui le remplace.
#[cfg(unix)]
#[test]
fn un_nom_hors_de_l_utf_8_ne_passe_pas_pour_une_butee() {
    use std::os::unix::ffi::OsStrExt;
    let (depot, kraken) = (depot("octet"), neuf("octet-lydite"));
    let (bac, depart) = pose(&depot, &kraken);
    butee(&bac, ".claude/latin-\u{FFFD}.md");
    fs::write(bac.join(".claude").join(std::ffi::OsStr::from_bytes(b"latin-\xe9.md")), "x").unwrap();
    assert_eq!(sans_claude(&bac, &depart).unwrap_err().code, Code::ClaudeTouche);
    let _ = fs::remove_dir_all(&depot);
    let _ = fs::remove_dir_all(&kraken);
}
