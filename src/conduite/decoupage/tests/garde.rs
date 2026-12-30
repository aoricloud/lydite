//! Un plan découpé que la PR ne publierait pas (8005) : montré par `--observer`, refusé sans lui avant toute vague, et
//! la règle que `--pr` ajoute à la consigne du découpeur. Ce que stdout et stderr en disent se joue sur le binaire,
//! dans `tests/decoupage_garde.rs`.

use super::*;

/// La règle de plus, sous `--pr`.
const REGLE: &str = "- aucun chemin de `fichiers` n'est sous `.github/`, sauf si l'objectif demande d'y changer un \
                     fichier : Lydite n'y publie rien, et rendrait alors le plan entier à l'humain ;\n";

#[test]
fn avec_pr_la_consigne_du_decoupeur_ferme_github_et_sans_pr_elle_ne_change_pas() {
    for source in [Source::Objectif("o"), Source::Issue(&Issue { numero: 9, titre: "t", corps: "c" })] {
        let (sans, avec) = (consigne(&source, "exit 0", false), consigne(&source, "exit 0", true));
        assert!(!sans.contains(".github/") && avec.contains(REGLE), "{avec}");
        assert_eq!(avec.replace(REGLE, ""), sans);
    }
}

#[test]
fn un_plan_sous_github_sort_en_0_avec_observer_et_ne_part_pas_sans_lui_8005() {
    let essai = Essai::nouveau("garde-github");
    distant_nu(&essai.racine, &essai.depot);
    let gh = gh_qui_suit(&essai.racine, &essai.depot);
    essai.poser(1, &plan_juste().replace("fichiers : sortie/", "fichiers : .github/ci.yml"));
    // `--observer` ne publie rien : le code est 0, plan refusé ou non.
    assert_eq!(essai.lancer(VERIFIER, true, Some(&gh)), Ok(ExitCode::SUCCESS));
    assert!(essai.garde("consigne-1.txt").contains(REGLE.trim_end()), "la règle est allée au découpeur");
    fs::remove_file(essai.faux.join("decoupe-1")).unwrap();
    let refus = essai.lancer(VERIFIER, false, Some(&gh)).unwrap_err();
    assert_eq!(refus.code, Code::PublicationRefusee, "{refus}");
    // Deux découpages notés, et aucune vague de plan : rien n'est construit, ni poussé.
    let evenements = essai.fil();
    assert_eq!(ouvertes(&evenements).len(), 2, "{evenements:?}");
    assert!(!evenements.iter().any(|e| matches!(e, Evenement::Joue { .. })));
    assert_eq!(git(&essai.depot, &["branch", "--list", "lydite/*"]), "");
    let _ = fs::remove_dir_all(&essai.racine);
}

#[test]
fn une_preuve_qui_cite_le_poste_n_arrete_que_ce_qui_publie_8005() {
    let essai = Essai::nouveau("garde-preuve");
    distant_nu(&essai.racine, &essai.depot);
    let gh = gh_qui_suit(&essai.racine, &essai.depot);
    // La racine de l'essai tient lieu de dossier personnel : la preuve la cite, et la PR la porterait.
    let preuve = format!("echo {}", essai.racine.display());
    essai.poser(1, &plan_juste().replace(&format!("preuve : {VERIFIER}"), &format!("preuve : {preuve}")));
    // Sans `--observer`, refusée avant le découpeur : aucune vague ne s'ouvre.
    let refus = essai.lancer(&preuve, false, Some(&gh)).unwrap_err();
    assert_eq!(refus.code, Code::PublicationRefusee, "{refus}");
    assert!(!essai.faux.join("decoupe-1").exists(), "aucun découpeur n'est parti");
    // Avec, le plan se découpe, et le code est 0.
    assert_eq!(essai.lancer(&preuve, true, Some(&gh)), Ok(ExitCode::SUCCESS));
    assert_eq!(decoupage(&essai.fil()).map(|(_, taches, ..)| taches), Some(2));
    let _ = fs::remove_dir_all(&essai.racine);
}
