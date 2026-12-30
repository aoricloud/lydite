//! Le banc des essais du mur d'une main entière (`sorte = commande`), constaté sur le binaire : `lydite rehearse` joue
//! `true`, puis trois fois la preuve d'un plan, sans lancer de main, sous un faux `bwrap` et un faux `lydite-reseau`
//! qui notent ce qu'ils reçoivent. Le vrai mur n'est pas joué, et rien ne cherche à en sortir. Unix seulement : le mur
//! est `bwrap`.

use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};

/// La variable qui tient la clé du fournisseur, que le profil nomme par `cle`.
pub const CLE: &str = "LYDITE_ESSAI_CLE";

/// Des variables, par leur nom.
pub type Variables = BTreeMap<String, String>;

/// Les variables que la coquille d'un faux ajoute d'elle-même : elles ne viennent pas de Lydite.
const DE_LA_COQUILLE: [&str; 4] = ["PWD", "OLDPWD", "SHLVL", "_"];

/// Un dossier neuf : un dépôt, sa base et une référence, un plan d'une tâche, un dossier de Lydite, un dossier
/// personnel, et les deux faux. Retiré à la fin. Son nom est court : le socket du filtre tient en 107 octets.
pub struct Banc {
    pub racine: PathBuf,
    /// Ce que Lydite reçoit, et rien d'autre.
    pub donnees: Variables,
    /// Le commit de référence du plan.
    pub reference: String,
}

/// Ce que les faux ont noté pendant une épreuve.
pub struct Releve {
    /// Les arguments du `bwrap` extérieur, un appel par rejeu.
    pub murs: Vec<Vec<String>>,
    /// Les variables que reçoit le `bwrap` extérieur, puis celles du second, le plus proche de la preuve, par rejeu.
    pub exterieures: Vec<Variables>,
    pub preuves: Vec<Variables>,
    /// Les arguments du faux `lydite-reseau` en `filtre`, un appel par ligne : ses domaines y sont.
    pub filtres: Vec<String>,
    /// Les variables que reçoit ce faux `lydite-reseau`, par appel.
    pub env_des_filtres: Vec<Variables>,
    /// Les variables que reçoit `bwrap --version`, l'épreuve qui précède tout mur, par appel de Lydite.
    pub epreuves: Vec<Variables>,
    /// Les octets du verrou que le second `bwrap` a lus au descripteur 9.
    pub verrou: Vec<u8>,
}

impl Drop for Banc {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.racine);
    }
}

impl Banc {
    pub fn neuf() -> Banc {
        static RANG: AtomicU32 = AtomicU32::new(0);
        let nom = format!("m{}-{}", std::process::id(), RANG.fetch_add(1, Ordering::SeqCst));
        let racine = std::env::temp_dir().join(nom);
        let _ = fs::remove_dir_all(&racine);
        fs::create_dir_all(&racine).unwrap();
        // Le chemin réel : le mur monte chaque chemin à son chemin réel.
        let racine = fs::canonicalize(racine).unwrap();
        for dir in ["depot", "l/profils", "humain", "faux"] {
            fs::create_dir_all(racine.join(dir)).unwrap();
        }
        fs::write(racine.join("gitconfig"), "").unwrap();
        poser_les_faux(&racine.join("faux"));
        let depot = racine.join("depot");
        let git = |args: &[&str]| {
            let sortie = Command::new("git").current_dir(&depot).args(args).output().unwrap();
            assert!(sortie.status.success(), "git {args:?} : {}", String::from_utf8_lossy(&sortie.stderr));
            String::from_utf8_lossy(&sortie.stdout).trim().to_string()
        };
        git(&["init", "-q"]);
        let commiter = |contenu: &str| {
            fs::write(depot.join("a.txt"), contenu).unwrap();
            git(&["add", "-A"]);
            let auteur = ["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"];
            git(&[&auteur[..], &["commit", "-q", "-m", contenu]].concat());
            git(&["rev-parse", "HEAD"])
        };
        let (base, reference) = (commiter("vieux"), commiter("neuf"));
        git(&["checkout", "-q", "--detach", &base]);
        let plan = "plan 1\nobjectif : o\npreuve : exit 0\n\ntache a\nfichiers : a.txt\n    Change a.\n";
        fs::write(racine.join("p.plan"), plan).unwrap();
        let texte = |chemin: &str| racine.join(chemin).to_string_lossy().into_owned();
        let donnees = [
            ("PATH", std::env::var("PATH").unwrap()),
            ("HOME", texte("humain")),
            ("USER", "humain".into()),
            ("GIT_CONFIG_GLOBAL", texte("gitconfig")),
            ("GIT_CONFIG_SYSTEM", texte("gitconfig")),
            ("LYDITE_DOSSIER", texte("l")),
            ("LYDITE_CLAUDE", texte("claude-absent")),
            ("LYDITE_BWRAP", texte("faux/bwrap")),
            ("LYDITE_RESEAU", texte("faux/lydite-reseau")),
        ];
        let donnees = donnees.into_iter().map(|(nom, valeur)| (nom.to_string(), valeur)).collect();
        Banc { racine, donnees, reference }
    }

    /// Lydite reçoit de plus ces variables.
    pub fn avec(mut self, variables: &[(&str, &str)]) -> Banc {
        self.donnees.extend(variables.iter().map(|(nom, valeur)| (nom.to_string(), valeur.to_string())));
        self
    }

    /// Le profil d'une main entière, avec ces lignes de plus.
    pub fn entier(&self, lignes: &str) -> String {
        format!(
            "sorte = commande\nprogramme = python3\nconducteur = /srv/outils/conducteur.py\n\
             api = https://api.exemple.test/v1\ncle = {CLE}\nmodele = m\nprix = m 1 2\nplafond = 1\n\
             mur = natif\n{lignes}"
        )
    }

    /// Le profil d'une main Claude Code au mur natif, avec ces lignes de plus.
    pub fn claude(&self, lignes: &str) -> String {
        format!("sorte = claude\nmur = natif\napi = https://api.exemple.test/v1\ncle = {CLE}\n{lignes}")
    }

    fn lydite(&self, args: &[&str]) -> Output {
        let mut commande = Command::new(env!("CARGO_BIN_EXE_lydite"));
        commande.args(args).current_dir(self.racine.join("depot")).env_clear().envs(&self.donnees).output().unwrap()
    }

    /// Accepte ce profil et répète le plan sous lui ; rend la sortie de la répétition.
    pub fn repeter(&self, profil: &str) -> Output {
        fs::write(self.racine.join("l").join("profils").join("p.profil"), profil).unwrap();
        for note in ["murs.txt", "exterieur.env", "preuve.env", "filtre.txt", "filtre.env", "version.env", "verrou.bin"]
        {
            let _ = fs::remove_file(self.racine.join("faux").join(note));
        }
        let accepte = self.lydite(&["accept", "p"]);
        assert_eq!(accepte.status.code(), Some(0), "{}", dit(&accepte));
        let plan = self.racine.join("p.plan");
        self.lydite(&["rehearse", "p", "--plan", &plan.to_string_lossy(), "--reference", &self.reference])
    }

    /// Ce que les faux ont noté d'une répétition qui passe : l'épreuve du mur, puis la preuve du plan sur la base,
    /// après la tâche, et après la fusion.
    pub fn relever(&self, profil: &str) -> Releve {
        let sortie = self.repeter(profil);
        assert_eq!(sortie.status.code(), Some(0), "{}", dit(&sortie));
        let faux = self.racine.join("faux");
        let lire = |nom: &str| fs::read_to_string(faux.join(nom)).unwrap_or_default();
        let murs: Vec<Vec<String>> = lire("murs.txt")
            .split("---fin\n")
            .filter(|m| !m.is_empty())
            .map(|m| m.lines().map(String::from).collect())
            .collect();
        let releve = Releve {
            murs,
            exterieures: notes(&lire("exterieur.env")),
            preuves: notes(&lire("preuve.env")),
            filtres: lire("filtre.txt").lines().map(String::from).collect(),
            env_des_filtres: notes(&lire("filtre.env")),
            epreuves: notes(&lire("version.env")),
            verrou: fs::read(faux.join("verrou.bin")).unwrap(),
        };
        let comptes = (releve.murs.len(), releve.exterieures.len(), releve.preuves.len());
        assert_eq!(comptes, (4, 4, 4), "quatre rejeux, deux bwrap chacun");
        releve
    }
}

pub fn dit(sortie: &Output) -> String {
    let (sortant, erreur) = (String::from_utf8_lossy(&sortie.stdout), String::from_utf8_lossy(&sortie.stderr));
    format!("code {:?}\nstdout : {sortant}\nstderr : {erreur}", sortie.status.code())
}

/// Les relevés d'un faux, un par appel, chacun fermé par `---`, sans ce que sa coquille ajoute.
fn notes(texte: &str) -> Vec<Variables> {
    let (mut releves, mut courant) = (Vec::new(), Variables::new());
    for ligne in texte.lines() {
        match ligne.split_once('=') {
            _ if ligne == "---" => releves.push(std::mem::take(&mut courant)),
            Some((nom, _)) if DE_LA_COQUILLE.contains(&nom) => {}
            Some((nom, valeur)) => drop(courant.insert(nom.into(), valeur.into())),
            None => panic!("une ligne sans `=` : {ligne:?}"),
        }
    }
    releves
}

/// Pose dans `dir` le faux `bwrap` et le faux `lydite-reseau`. Le `bwrap` extérieur note ses arguments et ses
/// variables ; le second, dans le premier, note ses variables et garde le verrou qu'il lit au descripteur 9 ; chacun
/// joue ce qui suit son premier `--`. Le faux `lydite-reseau`, en `filtre`, note ses arguments, dit `ready`, puis lit
/// son entrée jusqu'à sa fermeture ; en `relais`, il joue la suite.
fn poser_les_faux(dir: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let ici = format!("ici='{}'", dir.display());
    let suite = r#"while [ $# -gt 0 ] && [ "$1" != "--" ]; do shift; done; shift; exec "$@""#;
    let bwrap = [
        "#!/bin/sh",
        &ici,
        r#"case "$1" in"#,
        r#"  --version) { env; echo ---; } >> "$ici/version.env"; exit 0 ;;"#,
        r#"  --new-session) { for a in "$@"; do printf '%s\n' "$a"; done; echo '---fin'; } >> "$ici/murs.txt""#,
        r#"    { env; echo ---; } >> "$ici/exterieur.env" ;;"#,
        r#"  *) { env; echo ---; } >> "$ici/preuve.env"; cat <&9 > "$ici/verrou.bin" ;;"#,
        "esac",
        suite,
    ];
    let reseau = [
        "#!/bin/sh",
        &ici,
        r#"if [ "$1" = filtre ]; then"#,
        r#"  echo "$*" >> "$ici/filtre.txt"; { /usr/bin/env; echo ---; } >> "$ici/filtre.env""#,
        "  echo ready; exec /bin/cat > /dev/null",
        "fi",
        suite,
    ];
    for (nom, lignes) in [("bwrap", &bwrap[..]), ("lydite-reseau", &reseau[..])] {
        let chemin = dir.join(nom);
        fs::write(&chemin, lignes.join("\n") + "\n").unwrap();
        fs::set_permissions(&chemin, fs::Permissions::from_mode(0o755)).unwrap();
        chauffer(&chemin);
    }
}

/// Lance ce faux une fois (`--version`), jusqu'à ce que son `exec` parte : un autre essai qui lance un processus au
/// même instant tient un moment le descripteur d'écriture du script, et son `exec` rend alors « Text file busy ». Le
/// délai est un garde-fou, non une attente.
pub fn chauffer(faux: &Path) {
    let debut = Instant::now();
    loop {
        match Command::new(faux).args(["--version", "--", "true"]).stdin(Stdio::null()).output() {
            Err(e) if e.kind() == ErrorKind::ExecutableFileBusy && debut.elapsed() < Duration::from_secs(30) => {
                thread::sleep(Duration::from_millis(10));
            }
            autre => return assert!(autre.is_ok(), "{} ne part pas", faux.display()),
        }
    }
}
