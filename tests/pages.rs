//! `docs/thread.md` décrit chaque type de ligne du fil et ses champs, dans l'ordre où Lydite les écrit : la page suit
//! l'en-tête de `src/coeur/fil.rs`, que les essais du fil comparent eux-mêmes à ce que le code écrit.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

/// Un fichier du dépôt, sans les retours chariot que git a pu y poser sous Windows.
fn lu(chemin: &str) -> String {
    let chemin = Path::new(env!("CARGO_MANIFEST_DIR")).join(chemin);
    let texte = fs::read_to_string(&chemin).unwrap_or_else(|e| panic!("{} : {e}", chemin.display()));
    texte.replace("\r\n", "\n")
}

/// Les types que dit l'en-tête du fil, `- `<type> {<champs>}` :`, avec leurs champs. Un type dit sous deux formes
/// (`main.lancement`, avec et sans son `effort`) garde la plus longue.
fn types_de_l_en_tete() -> BTreeMap<String, Vec<String>> {
    let source = lu("src/coeur/fil.rs");
    let doc: String = source
        .lines()
        .map_while(|ligne| ligne.strip_prefix("//!"))
        .map(|ligne| format!("{} ", ligne.trim_start()))
        .collect();
    let mut types: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for morceau in doc.split("- `").skip(1) {
        let Some((dit, _)) = morceau.split_once('`') else { continue };
        let Some((genre, champs)) = dit.split_once(" {") else { continue };
        let Some(champs) = champs.strip_suffix('}') else { continue };
        let champs: Vec<String> = champs.split(',').map(|champ| champ.trim().to_string()).collect();
        let garde = types.entry(genre.to_string()).or_default();
        if champs.len() > garde.len() {
            *garde = champs;
        }
    }
    types
}

/// Les types que dit la page : un titre `### `<type>``, puis une rangée par champ, `| `<champ>` | … |`.
fn types_de_la_page() -> BTreeMap<String, Vec<String>> {
    let mut types: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut courant: Option<String> = None;
    for ligne in lu("docs/thread.md").lines() {
        if ligne.starts_with('#') {
            courant = ligne.strip_prefix("### `").and_then(|reste| reste.strip_suffix('`')).map(str::to_string);
            if let Some(genre) = &courant {
                assert!(types.insert(genre.clone(), Vec::new()).is_none(), "{genre} a deux titres");
            }
        } else if let (Some(genre), Some(reste)) = (&courant, ligne.strip_prefix("| `")) {
            let (champ, _) = reste.split_once('`').expect("un champ entre accents graves");
            types.get_mut(genre).unwrap().push(champ.to_string());
        }
    }
    types
}

#[test]
fn la_page_du_fil_dit_chaque_type_et_ses_champs_dans_l_ordre() {
    let (code, page) = (types_de_l_en_tete(), types_de_la_page());
    // Un relevé vide ne ferait rien rougir.
    for attendu in ["vague.ouverte", "vague.tache", "vague.fiche", "main.lancement", "forge.ci", "vague.fin"] {
        assert!(code.contains_key(attendu), "l'en-tête du fil ne dit pas {attendu} : {:?}", code.keys());
    }
    let manquent: Vec<&String> = code.keys().filter(|genre| !page.contains_key(*genre)).collect();
    let en_trop: Vec<&String> = page.keys().filter(|genre| !code.contains_key(*genre)).collect();
    assert!(manquent.is_empty() && en_trop.is_empty(), "docs/thread.md : il manque {manquent:?}, en trop {en_trop:?}");
    for (genre, champs) in &code {
        assert_eq!(&page[genre], champs, "les champs de {genre} dans docs/thread.md");
    }
}

#[test]
fn la_page_du_fil_dit_l_enveloppe_dans_l_ordre() {
    let page = lu("docs/thread.md");
    let (_, apres) = page.split_once("## The envelope\n").expect("le titre de l'enveloppe");
    let (enveloppe, _) = apres.split_once("\n## ").expect("un titre après l'enveloppe");
    let champs: Vec<&str> = enveloppe
        .lines()
        .filter_map(|ligne| ligne.strip_prefix("| `"))
        .filter_map(|reste| reste.split_once('`'))
        .map(|(champ, _)| champ)
        .collect();
    assert_eq!(champs, ["v", "seance", "seq", "instant", "origine", "origine_foi", "type"]);
}
