//! Ce qu'un profil `sorte = commande` ne permet pas, constaté sur le binaire par `lydite rehearse`, qui lit le profil
//! et le plan comme un lancement et ne lance aucune main : un plan né d'un rapport, un effort, un modèle sans prix, une
//! lecture qui montre un fichier de clés. Le même geste passe sous un profil Claude Code. Le découpage, qui n'a pas
//! d'épreuve, se juge à côté de son code (`src/conduite/mener/tests/commande.rs`).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Un dépôt d'un commit et d'une référence au-dessus, et un dossier de Lydite.
struct Essai {
    racine: PathBuf,
    reference: String,
}

impl Essai {
    fn neuf(nom: &str) -> Essai {
        let racine = std::env::temp_dir().join(format!("lydite-sorte-{nom}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&racine);
        fs::create_dir_all(racine.join("depot")).unwrap();
        fs::create_dir_all(racine.join("lydite").join("profils")).unwrap();
        let mut essai = Essai { racine, reference: String::new() };
        essai.git(&["init", "-q"]);
        let base = essai.commit("vieux");
        essai.reference = essai.commit("neuf");
        essai.git(&["checkout", "-q", "--detach", &base]);
        essai
    }

    fn git(&self, args: &[&str]) -> String {
        let sortie = Command::new("git").current_dir(self.racine.join("depot")).args(args).output().unwrap();
        assert!(sortie.status.success(), "git {args:?} : {}", dit(&sortie));
        String::from_utf8_lossy(&sortie.stdout).trim().to_string()
    }

    fn commit(&self, contenu: &str) -> String {
        fs::write(self.racine.join("depot").join("a.txt"), contenu).unwrap();
        self.git(&["add", "-A"]);
        let identite = ["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"];
        self.git(&[&identite[..], &["commit", "-q", "-m", contenu]].concat());
        self.git(&["rev-parse", "HEAD"])
    }

    /// Un fichier vide à ce chemin sous la racine, ses dossiers avec lui ; rend le chemin.
    fn poser(&self, chemin: &str) -> PathBuf {
        let chemin = chemin.split('/').fold(self.racine.clone(), |dir, nom| dir.join(nom));
        fs::create_dir_all(chemin.parent().unwrap()).unwrap();
        fs::write(&chemin, "").unwrap();
        chemin
    }

    /// Accepte un profil de cette sorte, `commande` ou `claude`, qui porte cette ligne en dernier, sa dixième sous
    /// `commande`, puis éprouve le plan sous lui.
    fn eprouver(&self, sorte: &str, derniere: &str, plan: &str) -> Output {
        let propre = match sorte {
            "commande" => format!(
                "programme = python\nconducteur = {}\napi = https://api.exemple.test\ncle = CLE_ESSAI\n\
                 modele = m\nprix = m 1 2\nplafond = 1\n",
                self.racine.join("conducteur").display()
            ),
            _ => String::new(),
        };
        let texte = format!("sorte = {sorte}\nmur = natif\n{propre}{derniere}\n");
        fs::write(self.racine.join("lydite").join("profils").join(format!("{sorte}.profil")), texte).unwrap();
        let fichier = self.racine.join("p.plan");
        fs::write(&fichier, plan).unwrap();
        let accepte = self.lydite(&["accept", sorte]);
        assert_eq!(accepte.status.code(), Some(0), "{}", dit(&accepte));
        self.lydite(&["rehearse", sorte, "--plan", &fichier.to_string_lossy(), "--reference", &self.reference])
    }

    /// `lydite <args>` dans le dépôt, sans rien de l'environnement de qui joue l'essai qui changerait sa réponse. Le
    /// mur natif est tenu par un faux `bwrap` qui rend 0 sans rien jouer.
    fn lydite(&self, args: &[&str]) -> Output {
        let mut commande = Command::new(env!("CARGO_BIN_EXE_lydite"));
        for (nom, _) in std::env::vars_os() {
            let lu = nom.to_string_lossy().to_uppercase();
            if ["LYDITE_", "CARGO_", "CLAUDE", "GIT_", "XDG_", "GH_"].iter().any(|debut| lu.starts_with(debut)) {
                commande.env_remove(&nom);
            }
        }
        let bwrap = if cfg!(windows) { self.racine.join("bwrap.cmd") } else { "true".into() };
        if cfg!(windows) {
            fs::write(&bwrap, "@exit /b 0\r\n").unwrap();
        }
        let personnel = self.racine.join("personnel");
        commande.args(args).current_dir(self.racine.join("depot")).env("HOME", &personnel);
        commande.env("USERPROFILE", personnel).env("LYDITE_DOSSIER", self.racine.join("lydite"));
        commande.env("LYDITE_BWRAP", bwrap).output().unwrap()
    }
}

impl Drop for Essai {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.racine);
    }
}

/// Un plan d'une tâche, avec ces lignes de plus à son en-tête et à sa tâche.
fn plan(entete: &str, tache: &str) -> String {
    format!("plan 1\nobjectif : o\npreuve : exit 0\n{entete}\ntache a\nfichiers : a.txt\n{tache}    Change a.\n")
}

/// Une ligne `lecture` de ces chemins.
fn lecture(chemins: &[&Path]) -> String {
    let dits: Vec<String> = chemins.iter().map(|chemin| chemin.display().to_string()).collect();
    format!("lecture = {}", dits.join(", "))
}

fn dit(sortie: &Output) -> String {
    let (dit, erreur) = (String::from_utf8_lossy(&sortie.stdout), String::from_utf8_lossy(&sortie.stderr));
    format!("code {:?}\nstdout : {dit}\nstderr : {erreur}", sortie.status.code())
}

/// L'épreuve a eu lieu, et sa tâche passe.
fn passe(sortie: &Output) {
    let texte = dit(sortie);
    assert!(sortie.status.code() == Some(0) && texte.contains("\n1 of 1 tasks pass"), "{texte}");
}

/// L'épreuve est refusée sous ce numéro, sans qu'une tâche se juge ; rend la preuve et la correction du refus.
fn refuse(sortie: &Output, numero: u16) -> (String, String) {
    let texte = dit(sortie);
    assert!(sortie.status.code() == Some(2) && !texte.contains("tasks pass"), "{texte}");
    let erreur = String::from_utf8_lossy(&sortie.stderr).into_owned();
    assert!(erreur.starts_with(&format!("lydite : {numero} ")), "{erreur}");
    let ligne = |debut: &str| erreur.lines().find_map(|ligne| ligne.trim_start().strip_prefix(debut)).unwrap();
    (ligne("seen: ").to_string(), ligne("fix: ").to_string())
}

#[test]
fn un_plan_ne_d_un_rapport_ne_se_joue_pas_sous_cette_sorte() {
    let essai = Essai::neuf("rapport");
    let origine = "report : scan_0123456789abcdef01234567 hsf_0a0a0a0a0a0a0a0a0a0a0a0a\n";
    let tache = "critique : oui\nred : declared\n";
    let (preuve, correction) = refuse(&essai.eprouver("commande", "", &plan(origine, tache)), 6042);
    let vu = "the profile commande is of the kind `commande`, and this plan was written from a report";
    assert!(preuve.starts_with(vu), "{preuve}");
    assert!(correction.contains("`claude`"), "{correction}");
    // Le même plan passe sans son origine, et avec elle sous Claude Code.
    passe(&essai.eprouver("commande", "", &plan("", tache)));
    passe(&essai.eprouver("claude", "", &plan(origine, tache)));
}

#[test]
fn un_effort_de_plan_est_refuse_sous_cette_sorte() {
    let essai = Essai::neuf("effort");
    let demande = plan("", "effort : high\n");
    let (preuve, correction) = refuse(&essai.eprouver("commande", "", &demande), 6033);
    assert!(preuve.starts_with("task a asks for effort high, ") && preuve.contains("`commande`"), "{preuve}");
    // Cette sorte n'a pas la clé `efforts_permis` : ni la preuve ni la correction n'en parlent.
    assert!(correction.starts_with("Remove the `effort` line"), "{correction}");
    assert!(!preuve.contains("efforts_permis") && !correction.contains("efforts_permis"), "{preuve}\n{correction}");
    passe(&essai.eprouver("claude", "", &demande));
}

#[test]
fn un_modele_de_plan_sans_prix_est_refuse_quota_ou_non() {
    let essai = Essai::neuf("prix");
    let quota = essai.racine.join("lydite").join("profils").join("quota");
    for pose in [false, true] {
        if pose {
            fs::write(&quota, "100\n").unwrap();
        }
        for (cle, tache) in [("modele", "modele : cher\n"), ("relance", "modele : m\nrelance : cher\n")] {
            let (preuve, correction) = refuse(&essai.eprouver("commande", "", &plan("", tache)), 6010);
            let vu = format!(
                "task a names the model cher (`{cle}`), and the profile commande has no price for it in `prix`"
            );
            assert_eq!(preuve, vu);
            // Ce que la personne fait, mot pour mot : le prix et l'accord, ou un autre modèle.
            assert_eq!(
                correction,
                "Add `cher <input> <output>`, in dollars per million tokens, to the `prix` line of the profile \
                 commande, then accept it: lydite accept commande. Or name, in the plan, a model that has a price \
                 there."
            );
        }
    }
    // Le modèle du profil a son prix, et un plan qui le nomme passe. Sous Claude Code, chez un autre fournisseur, le
    // même modèle sans prix passe l'épreuve, comme avant.
    passe(&essai.eprouver("commande", "", &plan("", "modele : m\nrelance : m\n")));
    let ailleurs = "api = https://api.exemple.test\ncle = CLE_ESSAI\nprix = m 1 2";
    passe(&essai.eprouver("claude", ailleurs, &plan("", "modele : cher\nrelance : cher\n")));
}

#[test]
fn une_lecture_qui_montre_un_fichier_de_cles_est_refusee_sur_sa_ligne() {
    let essai = Essai::neuf("cles");
    let [propre, env, auth, personnel] =
        ["propre/agent.py", "avec-env/.env", "avec-auth/auth.json", "personnel/agent/auth.json"]
            .map(|chemin| essai.poser(chemin));
    let [dossier_propre, dossier_env, dossier_auth] = [&propre, &env, &auth].map(|fichier| fichier.parent().unwrap());
    // Le dossier qui porte le fichier à sa racine, le fichier lui-même, le second de la liste, et un chemin en `~/`.
    let cas = [
        (lecture(&[dossier_env]), &env),
        (lecture(&[dossier_auth]), &auth),
        (lecture(&[&env]), &env),
        (lecture(&[&auth]), &auth),
        (lecture(&[dossier_propre, dossier_env]), &env),
        ("lecture = ~/agent".to_string(), &personnel),
        // Une barre ou un point à la fin ne cachent pas le fichier : sous `~/`, le mur l'ouvrirait.
        ("lecture = ~/agent/auth.json/".to_string(), &personnel),
        ("lecture = ~/agent/auth.json/.".to_string(), &personnel),
        ("lecture = ~/agent//auth.json//./.".to_string(), &personnel),
        (format!("{}/", lecture(&[&env])), &env),
        (format!("{}/.", lecture(&[&auth])), &auth),
    ];
    for (ligne, fichier) in &cas {
        let (preuve, _) = refuse(&essai.eprouver("commande", ligne, &plan("", "")), 6009);
        assert!(preuve.contains("commande.profil:10 : « lecture » : "), "{preuve}");
        assert!(preuve.contains(&format!("shows {}", fichier.display())), "{} : {preuve}", fichier.display());
        // Il ne promet que ce que Lydite regarde : deux noms, sur le chemin ou à sa racine.
        assert!(preuve.contains("a file called `.env` or `auth.json`"), "{preuve}");
        assert!(preuve.contains("nor a folder with one at its root"), "{preuve}");
        assert!(preuve.ends_with("(Lydite looks for these two names only, and no deeper)"), "{preuve}");
        // Un lancement le refuse de même, avant de chercher la clé du fournisseur, que rien ne pose ici.
        let (au_lancement, _) = refuse(&essai.lydite(&["launch", "commande", "objectif"]), 6009);
        assert_eq!(au_lancement, preuve);
    }
    // Les mêmes chemins passent sous Claude Code.
    let tous = format!("{}, ~/agent", lecture(&[dossier_env, dossier_auth, &env, &auth]));
    passe(&essai.eprouver("claude", &tous, &plan("", "")));
}

#[test]
fn un_fichier_de_cles_dans_une_autre_casse_est_refuse_nomme_ou_a_la_racine() {
    let essai = Essai::neuf("cles-casse");
    for nom in ["avec-env/.ENV", "avec-mixte/.Env", "avec-auth/AUTH.JSON", "avec-autre/Auth.json"] {
        let fichier = essai.poser(nom);
        for lue in [fichier.as_path(), fichier.parent().unwrap()] {
            let (preuve, _) = refuse(&essai.eprouver("commande", &lecture(&[lue]), &plan("", "")), 6009);
            // Où la casse s'ignore, Lydite peut le dire sous son nom ordinaire.
            let vu = format!("shows {}", fichier.display()).to_lowercase();
            assert!(preuve.to_lowercase().contains(&vu), "{preuve}");
        }
    }
    // Un dossier de ce nom n'en est toujours pas un.
    essai.poser("venv/.ENV/pyvenv.cfg");
    passe(&essai.eprouver("commande", &lecture(&[&essai.racine.join("venv")]), &plan("", "")));
}

/// Un dossier qui se traverse sans se lister ne dit pas s'il porte un fichier de clés dans une autre casse.
#[cfg(unix)]
#[test]
fn un_dossier_qui_ne_se_liste_pas_ne_dit_pas_qu_il_n_a_pas_de_fichier_de_cles() {
    use std::os::unix::fs::PermissionsExt;
    let essai = Essai::neuf("cles-sans-liste");
    let ferme = essai.racine.join("ferme");
    fs::create_dir(&ferme).unwrap();
    fs::set_permissions(&ferme, fs::Permissions::from_mode(0o111)).unwrap();
    // Sous root, il se liste : ce cas se saute.
    let vu = fs::read_dir(&ferme).is_err().then(|| essai.eprouver("commande", &lecture(&[&ferme]), &plan("", "")));
    fs::set_permissions(&ferme, fs::Permissions::from_mode(0o700)).unwrap();
    if let Some(vu) = vu {
        let preuve = refuse(&vu, 6009).0;
        assert!(preuve.contains("or Lydite cannot tell that it is absent"), "{preuve}");
    }
}

/// Un fichier de clés servi par un tube nommé, un lien cassé, et une entrée qu'on ne peut pas dire absente.
#[cfg(unix)]
#[test]
fn un_fichier_de_cles_qui_n_est_pas_ordinaire_ou_qu_on_ne_voit_pas_est_refuse() {
    let essai = Essai::neuf("cles-autres");
    let [tube, casse, boucle] = ["tube/auth.json", "casse/.env", "boucle/.env"].map(|nom| essai.racine.join(nom));
    for chemin in [&tube, &casse, &boucle] {
        fs::create_dir(chemin.parent().unwrap()).unwrap();
    }
    assert!(Command::new("mkfifo").arg(&tube).status().unwrap().success());
    std::os::unix::fs::symlink("pas-encore-la", &casse).unwrap();
    // Un lien qui mène à lui-même : le système ne dit pas « absent », il refuse de suivre.
    std::os::unix::fs::symlink(".env", &boucle).unwrap();
    for chemin in [&tube, &casse, &boucle] {
        for lue in [chemin, chemin.parent().unwrap(), &chemin.join("")] {
            let (preuve, _) = refuse(&essai.eprouver("commande", &lecture(&[lue]), &plan("", "")), 6009);
            let vu = format!("shows {}, or Lydite cannot tell that it is absent", chemin.display());
            assert!(preuve.contains(&vu), "{preuve}");
        }
    }
    // Un dossier que ce compte ne traverse pas ne dit pas ce qu'il porte. Sous root, il se traverse : ce cas se saute.
    use std::os::unix::fs::PermissionsExt;
    let ferme = essai.racine.join("ferme");
    fs::create_dir(&ferme).unwrap();
    fs::set_permissions(&ferme, fs::Permissions::from_mode(0o000)).unwrap();
    let vu = fs::read_dir(&ferme).is_err().then(|| essai.eprouver("commande", &lecture(&[&ferme]), &plan("", "")));
    fs::set_permissions(&ferme, fs::Permissions::from_mode(0o700)).unwrap();
    if let Some(vu) = vu {
        let preuve = refuse(&vu, 6009).0;
        let dit = format!("shows {}, or Lydite cannot tell that it is absent", ferme.join(".env").display());
        assert!(preuve.contains(&dit), "{preuve}");
    }
    // Un chemin absent, ou un fichier ordinaire d'un autre nom, n'en montre aucun.
    let autre = essai.poser("autre/agent.py");
    passe(&essai.eprouver("commande", &lecture(&[&essai.racine.join("absent"), &autre]), &plan("", "")));
}

#[test]
fn une_lecture_sans_fichier_de_cles_a_sa_racine_passe() {
    let essai = Essai::neuf("sans-cles");
    // Un dossier nommé `.env` (un environnement Python), un fichier de clés plus bas que la racine, un autre nom, dans
    // un dossier et nommé lui-même.
    for fichier in ["venv/.env/pyvenv.cfg", "profond/sous/auth.json", "autre/.env.exemple", "autre/auth.json.txt"] {
        essai.poser(fichier);
    }
    let exemple = essai.racine.join("autre").join(".env.exemple");
    let chemins = ["venv", "profond", "autre"].map(|nom| essai.racine.join(nom));
    let ligne = lecture(&[&chemins[0], &chemins[1], &chemins[2], &exemple]);
    passe(&essai.eprouver("commande", &ligne, &plan("", "")));
}

/// Le mur natif lirait `~//x` sous le dossier personnel ; un autre lecteur, peut-être à la racine du disque.
#[test]
fn une_barre_de_plus_apres_le_dossier_personnel_est_refusee_sous_les_deux_sortes() {
    let essai = Essai::neuf("barres");
    for sorte in ["claude", "commande"] {
        for chemin in ["~//.claude", "~//srv/x", "~///x", "~//", "~/y, ~//x", "~/./x", "~/.//x", "~/ /x"] {
            let profils = essai.racine.join("lydite").join("profils");
            let texte = format!("sorte = {sorte}\nlecture = {chemin}\n");
            fs::write(profils.join("p.profil"), texte).unwrap();
            let (preuve, _) = refuse(&essai.lydite(&["accept", "p"]), 6009);
            assert!(preuve.ends_with("write `~/x`, not `~//x`"), "{chemin} : {preuve}");
        }
    }
    // Un dossier peut s'appeler `...`, et une barre de plus ailleurs ne mène pas à la racine.
    for chemin in ["~/.../x", "~/a//x"] {
        let profil = essai.racine.join("lydite").join("profils").join("p.profil");
        fs::write(profil, format!("sorte = claude\nlecture = {chemin}\n")).unwrap();
        let sortie = essai.lydite(&["accept", "p"]);
        assert_eq!(sortie.status.code(), Some(0), "{chemin} : {}", dit(&sortie));
    }
}

/// Le refus vient avant que rien ne se joue, et une tâche qui ne nomme que sa relance est jugée.
#[test]
fn le_modele_sans_prix_est_refuse_avant_que_rien_ne_se_joue() {
    let essai = Essai::neuf("prix-avant");
    for tache in ["modele : cher\n", "relance : cher\n"] {
        let sortie = essai.eprouver("commande", "", &plan("", tache));
        refuse(&sortie, 6010);
        assert!(!dit(&sortie).contains("rehearsal-"), "rien ne se joue avant : {}", dit(&sortie));
    }
}
