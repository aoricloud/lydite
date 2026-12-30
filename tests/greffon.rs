//! Le plugin Hermes (`hermes/outils.py`) ne lance que des mains Claude Code : il le lit dans ce que `lydite profile`
//! écrit, par deux débuts de rangée. Cet essai les prend dans son code et les cherche dans ce que le binaire écrit
//! vraiment : une rangée renommée d'un seul côté rougit ici, au lieu de fermer le plugin à tous, ou de l'ouvrir à une
//! autre main. Et les pages du plugin disent la même règle, la partie « From Hermes » du README comprise.

use std::fs;
use std::path::Path;
use std::process::Command;

/// La valeur de la constante `nom` de `hermes/outils.py`, un texte entre guillemets sur une ligne.
fn constante(nom: &str) -> String {
    let chemin = Path::new(env!("CARGO_MANIFEST_DIR")).join("hermes").join("outils.py");
    let code = fs::read_to_string(chemin).unwrap();
    let debut = format!("{nom} = \"");
    let valeur = code.lines().find_map(|ligne| ligne.strip_prefix(&debut)?.strip_suffix('"'));
    valeur.unwrap_or_else(|| panic!("hermes/outils.py ne donne pas {nom}")).to_string()
}

/// Un chemin absolu pour le système qui joue l'essai : il n'est jamais lu.
fn absolu(nom: &str) -> String {
    if cfg!(windows) { format!(r"C:\outils\{nom}") } else { format!("/outils/{nom}") }
}

#[test]
fn les_deux_rangees_que_le_plugin_cherche_sont_celles_que_lydite_ecrit() {
    let racine = std::env::temp_dir().join(format!("lydite-greffon-{}", std::process::id()));
    let _ = fs::remove_dir_all(&racine);
    let profils = racine.join("lydite").join("profils");
    fs::create_dir_all(&profils).unwrap();
    let commande = format!(
        "sorte = commande\nprogramme = {}\nconducteur = {}\napi = https://api.exemple.test/v1\n\
         cle = LYDITE_ESSAI_CLE\nmodele = grand\nprix = grand 0.30 1.20\nplafond = 0.50\nmur = natif\n",
        absolu("python"),
        absolu("conducteur.py")
    );
    let ailleurs = "sorte = claude\nmur = natif\napi = https://api.exemple.test/v1\ncle = LYDITE_ESSAI_CLE\n\
                    api_relecteur = anthropic\nmodele = grand\nefforts_permis = low, high\nprix = grand 0.30 1.20\n";
    let ecrits = [
        ("commande", Some(commande.as_str())),
        ("claude", None),
        ("exige", Some("sorte = claude\nmur = exige\n")),
        ("demande", Some("sorte = claude\nmur = demande\n")),
        ("ailleurs", Some(ailleurs)),
    ];
    let (sorte, claude_code) = (constante("RANGEE_D_UNE_SORTE"), constante("RANGEE_DE_CLAUDE_CODE"));
    for (nom, texte) in ecrits {
        if let Some(texte) = texte {
            fs::write(profils.join(format!("{nom}.profil")), texte).unwrap();
        }
        // `profil` est le mot que le plugin emploie.
        let [_, rangees] = ["accept", "profil"].map(|mot| {
            let mut lydite = Command::new(env!("CARGO_BIN_EXE_lydite"));
            lydite.args([mot, nom]).current_dir(&racine).env_remove("CLAUDE_CONFIG_DIR");
            lydite.env("LYDITE_DOSSIER", racine.join("lydite"));
            lydite.env("HOME", &racine).env("USERPROFILE", &racine);
            let sortie = lydite.output().unwrap();
            assert_eq!(sortie.status.code(), Some(0), "{mot} {nom} : {}", String::from_utf8_lossy(&sortie.stderr));
            String::from_utf8(sortie.stdout).unwrap()
        });
        let vues = [&sorte, &claude_code].map(|debut| rangees.split('\n').filter(|r| r.starts_with(debut)).count());
        assert_eq!(vues, if nom == "commande" { [1, 0] } else { [0, 1] }, "{nom} :\n{rangees}");
    }
    let _ = fs::remove_dir_all(&racine);
}

/// Le texte de `chemin`, ses fins de ligne et ses pliures rendues par une seule espace.
fn a_plat(chemin: &str) -> String {
    let texte = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(chemin)).unwrap();
    texte.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn les_textes_du_plugin_disent_la_meme_regle() {
    let readme = a_plat("README.md");
    let (_, suite) = readme.split_once(" ## From Hermes ").unwrap();
    let fiche = a_plat("hermes/CATALOGUE.md");
    let (_, entree) = fiche.split_once(" description: \"").unwrap();
    // La description est ce que Hermes montre de la fiche avant l'installation.
    assert!(entree.split('"').next().unwrap().contains("a profile that does not run Claude Code is refused"));
    let textes = [
        ("README.md, From Hermes", suite.split(" ## ").next().unwrap().to_string()),
        ("la notice", a_plat("hermes/skills/driving-lydite/SKILL.md")),
        ("hermes/README.md", a_plat("hermes/README.md")),
        ("hermes/CATALOGUE.md", fiche),
    ];
    for (nom, texte) in textes {
        for voulu in
            ["`sorte = commande`", "a profile that does not run Claude Code", "`lydite launch", " own terminal"]
        {
            assert!(texte.contains(voulu), "{nom} ne dit pas {voulu:?}");
        }
        for perime in ["never Hermes agents", "are not Hermes agents"] {
            assert!(!texte.contains(perime), "{nom} dit encore {perime:?}");
        }
    }
}
