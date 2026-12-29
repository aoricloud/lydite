//! Les témoins du mur natif d'un profil Claude Code, constatés sur le binaire : l'environnement que reçoit la preuve,
//! celui que reçoit le filtre réseau, et les octets du verrou. Ce qu'ils doivent être s'écrit ici en entier, sans
//! passer par le code qu'ils jugent : une vague qui change le mur d'une autre sorte de main doit les laisser verts.
//!
//! `lydite rehearse` joue la preuve d'un plan sans lancer de main : quatre fois, l'épreuve du mur comprise. Un faux
//! `bwrap` et un faux `lydite-reseau` notent ce qu'ils reçoivent. Lydite ne reçoit que les variables nommées ici, de la
//! machine le seul `PATH` et ce que Windows demande pour lancer un programme. Le vrai mur n'est pas joué, et rien ne
//! cherche à en sortir.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

/// Le verrou de la machine, une instruction de 8 octets par ligne : son code, ses deux sauts, sa constante.
#[cfg(target_arch = "x86_64")]
const VERROU: &[[u8; 8]] = &[
    [0x20, 0, 0, 0, 0x04, 0, 0, 0],    // charge l'architecture
    [0x15, 0, 0, 9, 0x3e, 0, 0, 0xc0], // une autre que x86_64 : tue
    [0x20, 0, 0, 0, 0, 0, 0, 0],       // charge le numéro d'appel
    [0x35, 0, 7, 0, 0, 0, 0, 0x40],    // un appel x32 : tue
    [0x15, 0, 7, 0, 0xa9, 0x01, 0, 0], // io_uring_setup : refuse
    [0x15, 0, 6, 0, 0xaa, 0x01, 0, 0], // io_uring_enter : refuse
    [0x15, 0, 5, 0, 0xab, 0x01, 0, 0], // io_uring_register : refuse
    [0x15, 0, 0, 5, 0x29, 0, 0, 0],    // un autre appel que socket : permet
    [0x20, 0, 0, 0, 0x10, 0, 0, 0],    // charge la famille du socket
    [0x15, 0, 2, 0, 0x01, 0, 0, 0],    // AF_UNIX : refuse
    [0x15, 0, 1, 2, 0x28, 0, 0, 0],    // AF_VSOCK : refuse ; une autre : permet
    [0x06, 0, 0, 0, 0, 0, 0, 0x80],    // tue le processus
    [0x06, 0, 0, 0, 0x01, 0, 0x05, 0], // refuse, EPERM
    [0x06, 0, 0, 0, 0, 0, 0xff, 0x7f], // permet
];
#[cfg(target_arch = "aarch64")]
const VERROU: &[[u8; 8]] = &[
    [0x20, 0, 0, 0, 0x04, 0, 0, 0],    // charge l'architecture
    [0x15, 0, 0, 8, 0xb7, 0, 0, 0xc0], // une autre qu'aarch64 : tue
    [0x20, 0, 0, 0, 0, 0, 0, 0],       // charge le numéro d'appel
    [0x15, 0, 7, 0, 0xa9, 0x01, 0, 0], // io_uring_setup : refuse
    [0x15, 0, 6, 0, 0xaa, 0x01, 0, 0], // io_uring_enter : refuse
    [0x15, 0, 5, 0, 0xab, 0x01, 0, 0], // io_uring_register : refuse
    [0x15, 0, 0, 5, 0xc6, 0, 0, 0],    // un autre appel que socket : permet
    [0x20, 0, 0, 0, 0x10, 0, 0, 0],    // charge la famille du socket
    [0x15, 0, 2, 0, 0x01, 0, 0, 0],    // AF_UNIX : refuse
    [0x15, 0, 1, 2, 0x28, 0, 0, 0],    // AF_VSOCK : refuse ; une autre : permet
    [0x06, 0, 0, 0, 0, 0, 0, 0x80],    // tue le processus
    [0x06, 0, 0, 0, 0x01, 0, 0x05, 0], // refuse, EPERM
    [0x06, 0, 0, 0, 0, 0, 0xff, 0x7f], // permet
];

/// La variable qui tient la clé du fournisseur, que le profil nomme par `cle`.
const CLE: &str = "LYDITE_ESSAI_CLE";

/// Ce que la preuve ne reçoit pas : la session et la connexion de Claude, les jetons et les moyens de s'authentifier de
/// l'humain, les variables de git qui nomment un dépôt, les jetons des registres de cargo et les variables qui mènent
/// sa compilation hors du bac, et la clé du fournisseur.
const RETIREES: [&str; 33] = [
    CLE,
    "CLAUDECODE",
    "CLAUDE_CODE_ESSAI",
    "CLAUDE_CONFIG_DIR",
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "ANTHROPIC_BASE_URL",
    "ANTHROPIC_ESSAI",
    "GH_TOKEN",
    "GITHUB_TOKEN",
    "GH_ENTERPRISE_TOKEN",
    "GITHUB_ENTERPRISE_TOKEN",
    "GH_CONFIG_DIR",
    "GIT_SSH_COMMAND",
    "GIT_SSH",
    "GIT_ASKPASS",
    "SSH_ASKPASS",
    "SSH_AUTH_SOCK",
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_COMMON_DIR",
    "GIT_OBJECT_DIRECTORY",
    "GIT_NAMESPACE",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_CONFIG_PARAMETERS",
    "GIT_CONFIG_COUNT",
    "GIT_EXEC_PATH",
    "CARGO_REGISTRY_TOKEN",
    "CARGO_REGISTRIES_ESSAI_TOKEN",
    "CARGO_TARGET_DIR",
    "CARGO_BUILD_TARGET_DIR",
    "CARGO_BUILD_BUILD_DIR",
];

/// Les variables que la coquille d'un faux ajoute d'elle-même : elles ne viennent pas de Lydite.
const DE_LA_COQUILLE: [&str; 5] = ["PWD", "OLDPWD", "SHLVL", "_", "PROMPT"];

/// Les variables que le mur pose quand le profil permet un domaine : la preuve ne sort que par le relais.
#[cfg(unix)]
const DU_RELAIS: [(&str, &str); 8] = [
    ("HTTP_PROXY", "http://127.0.0.1:3128"),
    ("HTTPS_PROXY", "http://127.0.0.1:3128"),
    ("http_proxy", "http://127.0.0.1:3128"),
    ("https_proxy", "http://127.0.0.1:3128"),
    ("ALL_PROXY", "http://127.0.0.1:3128"),
    ("all_proxy", "http://127.0.0.1:3128"),
    ("NO_PROXY", "localhost,127.0.0.1,::1"),
    ("no_proxy", "localhost,127.0.0.1,::1"),
];

/// Des variables, par leur nom.
type Variables = BTreeMap<String, String>;

/// Ce qu'une épreuve a montré.
struct Releve {
    /// Les variables que Lydite a reçues.
    donnees: Variables,
    /// Ce que le `bwrap` le plus proche de la preuve a reçu, un par rejeu : `bwrap` le lui passe tel quel. C'est le
    /// second, qui pose le verrou ; sous Windows, où le faux ne joue rien, c'est le premier.
    preuves: Vec<Variables>,
    /// Ce que chaque filtre réseau a reçu, un par rejeu ; aucun sans domaine.
    filtres: Vec<Variables>,
    /// Les octets du verrou que le second `bwrap` reçoit.
    verrou: Vec<u8>,
    /// Le dossier des bacs, où vit le temporaire de chacun.
    bacs: PathBuf,
}

/// Les relevés d'un profil sans domaine, puis d'un profil qui en permet un, joués une fois pour tous les essais, l'un
/// après l'autre : aucun faux ne s'écrit pendant qu'un autre fil d'exécution lance un processus.
fn releves() -> &'static (Releve, Option<Releve>) {
    static RELEVES: OnceLock<(Releve, Option<Releve>)> = OnceLock::new();
    // Le filtre réseau n'existe que sous Unix : Lydite le lance par son chemin réel, que `cmd` ne sait pas ouvrir.
    RELEVES.get_or_init(|| (relever("a", ""), cfg!(unix).then(|| relever("b", "reseau = exemple.test\n"))))
}

/// Joue `lydite rehearse` sous un profil Claude Code au mur natif, avec ces lignes de plus, et rend ce que les faux ont
/// noté. Les noms sont courts : le socket du filtre vit sous le dossier de Lydite, et tient en 107 octets.
fn relever(suffixe: &str, lignes: &str) -> Releve {
    let racine = std::env::temp_dir().join(format!("t{}{suffixe}", std::process::id()));
    let _ = fs::remove_dir_all(&racine);
    let (depot, dossier) = (racine.join("depot"), racine.join("l"));
    for dir in [&depot, &dossier.join("profils"), &racine.join("humain"), &racine.join("faux")] {
        fs::create_dir_all(dir).unwrap();
    }
    fs::write(racine.join("gitconfig"), "").unwrap();
    let (bwrap, reseau) = poser_les_faux(&racine.join("faux"));

    // Un dépôt, sa base et une référence d'un fichier ; un plan d'une tâche, dont la preuve ne demande aucun programme.
    let git = |args: &[&str]| {
        let sortie = Command::new("git").current_dir(&depot).args(args).output().unwrap();
        assert!(sortie.status.success(), "git {args:?} : {}", String::from_utf8_lossy(&sortie.stderr));
        String::from_utf8_lossy(&sortie.stdout).trim().to_string()
    };
    git(&["init", "-q"]);
    let commiter = |contenu: &str| {
        fs::write(depot.join("a.txt"), contenu).unwrap();
        git(&["add", "-A"]);
        git(&[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-q",
            "-m",
            contenu,
        ]);
        git(&["rev-parse", "HEAD"])
    };
    let (base, reference) = (commiter("vieux"), commiter("neuf"));
    git(&["checkout", "-q", "--detach", &base]);
    let plan = racine.join("p.plan");
    fs::write(&plan, "plan 1\nobjectif : o\npreuve : exit 0\n\ntache a\nfichiers : a.txt\n    Change a.\n").unwrap();
    let profil = format!("sorte = claude\nmur = natif\napi = https://api.exemple.test/x\ncle = {CLE}\n{lignes}");
    fs::write(dossier.join("profils").join("p.profil"), profil).unwrap();

    let donnees = donnees(&racine, &dossier, &bwrap, &reseau);
    let lydite = |args: &[&str]| {
        let mut commande = Command::new(env!("CARGO_BIN_EXE_lydite"));
        let sortie = commande.args(args).current_dir(&depot).env_clear().envs(&donnees).output().unwrap();
        let (dit, erreur) = (String::from_utf8_lossy(&sortie.stdout), String::from_utf8_lossy(&sortie.stderr));
        assert_eq!(sortie.status.code(), Some(0), "lydite {args:?}\nstdout : {dit}\nstderr : {erreur}");
    };
    lydite(&["accept", "p"]);
    lydite(&["rehearse", "p", "--plan", &plan.to_string_lossy(), "--reference", &reference]);

    let faux = racine.join("faux");
    let releve = Releve {
        donnees,
        preuves: notes(&faux.join("preuve.env")),
        filtres: notes(&faux.join("filtre.env")),
        verrou: fs::read(faux.join("verrou.bin")).unwrap(),
        bacs: dossier.join("bacs"),
    };
    let _ = fs::remove_dir_all(&racine);
    releve
}

/// Tout ce que Lydite reçoit : ce qu'il faut pour partir, ses propres variables, celles de l'humain qui passent à la
/// preuve, puis les [`RETIREES`], chacune à une valeur reconnaissable.
fn donnees(racine: &Path, dossier: &Path, bwrap: &Path, reseau: &Path) -> Variables {
    let texte = |chemin: PathBuf| chemin.to_string_lossy().into_owned();
    let mut donnees: Variables = [
        ("PATH", std::env::var("PATH").unwrap()),
        ("HOME", texte(racine.join("humain"))),
        ("USERPROFILE", texte(racine.join("humain"))),
        ("USER", "humain".into()),
        ("LANG", "C".into()),
        ("TZ", "UTC".into()),
        ("TMPDIR", texte(racine.join("humain"))),
        ("HTTPS_PROXY", "http://mandataire.exemple.test:8080".into()),
        ("GIT_CONFIG_GLOBAL", texte(racine.join("gitconfig"))),
        ("GIT_CONFIG_SYSTEM", texte(racine.join("gitconfig"))),
        ("MCP_ESSAI", "mcp".into()),
        // Un nom que Lydite ne connaît pas : aujourd'hui il passe à la preuve, comme tout ce qu'elle ne retire pas.
        ("NOM_INCONNU_DE_LYDITE", "inconnu".into()),
        ("LYDITE_DOSSIER", texte(dossier.into())),
        ("LYDITE_CLAUDE", texte(racine.join("claude-absent"))),
        ("LYDITE_BWRAP", texte(bwrap.into())),
        ("LYDITE_RESEAU", texte(reseau.into())),
    ]
    .into_iter()
    .map(|(nom, valeur)| (nom.to_string(), valeur))
    .collect();
    // Sans elles, aucun programme ne part sous Windows.
    for nom in ["SYSTEMROOT", "COMSPEC", "PATHEXT", "TEMP", "TMP"].into_iter().filter(|_| cfg!(windows)) {
        donnees.insert(nom.into(), std::env::var(nom).unwrap());
    }
    // Deux d'entre elles nomment un dossier, que Lydite ferme : il faut un chemin absolu.
    donnees.extend(RETIREES.map(|nom| (nom.to_string(), texte(racine.join("humain").join(nom.to_lowercase())))));
    donnees
}

/// Pose dans `dir` le faux `bwrap` et le faux `lydite-reseau`, et rend leurs chemins. Le second `bwrap`, dans le
/// premier, note ses variables et garde le verrou qu'il lit au descripteur 9 ; chacun joue ce qui suit son premier
/// `--`. Le faux `lydite-reseau` note ses variables en `filtre`, dit `ready`, puis lit son entrée jusqu'à sa
/// fermeture ; en `relais`, il joue la suite. Sous Windows, le faux `bwrap` ne joue rien : il garde le verrou du
/// dossier temporaire, et rend 0.
fn poser_les_faux(dir: &Path) -> (PathBuf, PathBuf) {
    if cfg!(windows) {
        let bwrap = dir.join("bwrap.cmd");
        let lignes = [
            "@echo off",
            r#"if "%~1"=="--version" exit /b 0"#,
            r#"(set & echo ---)>>"%~dp0preuve.env""#,
            r#"copy /b /y "%TMPDIR%\verrou-*.bpf" "%~dp0verrou.bin" >nul"#,
            "exit /b %errorlevel%",
        ];
        fs::write(&bwrap, lignes.map(|ligne| format!("{ligne}\r\n")).concat()).unwrap();
        return (bwrap, dir.join("lydite-reseau-absent"));
    }
    let ici = format!("ici='{}'", dir.display());
    let suite = r#"while [ $# -gt 0 ] && [ "$1" != "--" ]; do shift; done; shift; exec "$@""#;
    let bwrap = [
        "#!/bin/sh",
        &ici,
        r#"case "$1" in"#,
        "  --version) exit 0 ;;",
        "  --new-session) ;;",
        r#"  *) { env; echo ---; } >> "$ici/preuve.env"; cat <&9 > "$ici/verrou.bin" ;;"#,
        "esac",
        suite,
    ];
    let reseau = [
        "#!/bin/sh",
        &ici,
        r#"if [ "$1" = filtre ]; then { env; echo ---; } >> "$ici/filtre.env"; echo ready; exec cat > /dev/null; fi"#,
        suite,
    ];
    let poser = |nom: &str, lignes: &[&str]| {
        let chemin = dir.join(nom);
        fs::write(&chemin, lignes.join("\n") + "\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&chemin, fs::Permissions::from_mode(0o755)).unwrap();
        }
        chemin
    };
    (poser("bwrap", &bwrap), poser("lydite-reseau", &reseau))
}

/// Les relevés d'un faux, un par appel, chacun fermé par `---`, sans ce que sa coquille ajoute ; aucun s'il n'a pas été
/// appelé.
fn notes(fichier: &Path) -> Vec<Variables> {
    let texte = fs::read(fichier).map(|octets| String::from_utf8_lossy(&octets).into_owned()).unwrap_or_default();
    let (mut releves, mut courant) = (Vec::new(), Variables::new());
    for ligne in texte.lines() {
        match ligne.split_once('=') {
            _ if ligne == "---" => releves.push(std::mem::take(&mut courant)),
            Some((nom, _)) if DE_LA_COQUILLE.contains(&nom) => {}
            Some((nom, valeur)) => drop(courant.insert(nom.into(), valeur.into())),
            None => panic!("une ligne sans `=` dans {} : {ligne:?}", fichier.display()),
        }
    }
    releves
}

/// Chaque rejeu a reçu ces variables, ni plus ni moins, et en `TMPDIR` le dossier temporaire de son bac.
fn chaque_preuve_recoit(releve: &Releve, attendues: &Variables) {
    // L'épreuve du mur, puis la preuve du plan sur la base, après la tâche, et après la fusion.
    assert_eq!(releve.preuves.len(), 4);
    for preuve in &releve.preuves {
        let mut recues = preuve.clone();
        let temporaire = PathBuf::from(recues.remove("TMPDIR").expect("la preuve a son dossier temporaire"));
        assert_eq!(temporaire.parent(), Some(releve.bacs.as_path()), "{}", temporaire.display());
        let nom = temporaire.file_name().unwrap().to_string_lossy().into_owned();
        assert!(nom.len() == 16 && nom.ends_with(".tmp"), "douze chiffres, puis `.tmp` : {nom}");
        assert_eq!(&recues, attendues);
    }
}

/// Ce que Lydite a reçu, moins ce que la preuve ne reçoit pas ; `TMPDIR` se juge à part.
fn sans_les_retirees(donnees: &Variables) -> Variables {
    let passe = |nom: &String| !RETIREES.contains(&nom.as_str()) && nom != "TMPDIR";
    donnees.iter().filter(|(nom, _)| passe(nom)).map(|(nom, valeur)| (nom.clone(), valeur.clone())).collect()
}

#[test]
fn sous_le_mur_natif_la_preuve_recoit_les_variables_de_lydite_sauf_celles_qu_il_retire() {
    let (sans_domaine, _) = releves();
    chaque_preuve_recoit(sans_domaine, &sans_les_retirees(&sans_domaine.donnees));
    assert!(sans_domaine.filtres.is_empty(), "sans domaine, aucun filtre ne part");
}

#[cfg(unix)]
#[test]
fn avec_un_domaine_la_preuve_recoit_de_plus_les_variables_du_relais() {
    let (_, avec_domaine) = releves();
    let avec_domaine = avec_domaine.as_ref().unwrap();
    let mut attendues = sans_les_retirees(&avec_domaine.donnees);
    attendues.extend(DU_RELAIS.map(|(nom, valeur)| (nom.to_string(), valeur.to_string())));
    chaque_preuve_recoit(avec_domaine, &attendues);
}

#[cfg(unix)]
#[test]
fn le_filtre_reseau_ne_recoit_aucune_variable() {
    let (_, avec_domaine) = releves();
    let avec_domaine = avec_domaine.as_ref().unwrap();
    assert_eq!(avec_domaine.filtres.len(), 4, "un filtre par rejeu");
    for filtre in &avec_domaine.filtres {
        assert_eq!(filtre, &Variables::new());
    }
}

#[test]
fn le_verrou_de_la_preuve_est_a_l_octet_celui_qui_est_dit_en_tete() {
    let (sans_domaine, avec_domaine) = releves();
    assert_eq!(sans_domaine.verrou, VERROU.concat());
    if let Some(avec_domaine) = avec_domaine {
        assert_eq!(avec_domaine.verrou, VERROU.concat(), "le même avec un domaine");
    }
}
