//! Le mur d'une main entière (`sorte = commande`), sans mur : où `bwrap` se cherche, et ce que la racine compte.

use super::*;

#[test]
fn le_chemin_entier_se_cherche_dans_les_seuls_dossiers_absolus() {
    // `cargo test` part du dossier du dépôt : ce dossier relatif existe, et le fichier y est.
    let (relatif, depot) = (Path::new("src/branchements"), env::current_dir().unwrap());
    let absolu = depot.join("src").join("branchements");
    let cherche = |dossiers: &[&Path]| chemin_entier("natif.rs".as_ref(), Some(env::join_paths(dossiers).unwrap()));
    assert!(relatif.join("natif.rs").is_file(), "sans ce fichier, l'essai ne prouverait rien");
    assert_eq!(cherche(&[relatif, &absolu]), Ok(absolu.join("natif.rs")));
    assert!(cherche(&[relatif]).unwrap_err().contains("natif.rs is in no absolute folder of PATH"));
    // Un chemin relatif se rend absolu depuis le dossier de Lydite : lancé tel quel, il se lirait depuis le bac.
    assert_eq!(chemin_entier("src/bwrap".as_ref(), None), Ok(depot.join("src").join("bwrap")));
}

#[cfg(unix)]
#[test]
fn les_entrees_de_la_racine_comptent_ses_fichiers_et_pas_ses_liens() {
    let dir = dossier("natif-racine");
    fs::create_dir(dir.join("opt")).unwrap();
    fs::write(dir.join("echange.img"), "").unwrap();
    std::os::unix::fs::symlink("opt", dir.join("bin")).unwrap();
    assert_eq!(entrees_de_la_racine(&dir).unwrap(), vec![dir.join("echange.img"), dir.join("opt")]);
    // Une racine qui ne se lit pas est une erreur, jamais une racine sans rien à fermer.
    assert!(entrees_de_la_racine(&dir.join("absente")).is_err());
    let _ = fs::remove_dir_all(&dir);
}
