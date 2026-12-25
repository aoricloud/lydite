//! Un plan qui ne pourrait jamais bien finir est refusé avant la première main, joué sur le binaire lui-même. Sans
//! cargo, sans srt et sans réseau : le profil demande le mur sans l'exiger, `claude` est un faux qui ne laisse qu'une
//! trace, le distant `origin` est un dépôt nu à côté, et `gh` un faux qui se dit connecté.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// L'URL d'`origin` : `forge.test` ne se résout jamais, et `insteadOf` la renvoie au dépôt nu.
const URL: &str = "https://forge.test/p/d";

/// Un dépôt dont la base a les dossiers `src/` et `.github/`, son distant nu, un dossier de Lydite où le profil `libre`
/// est accepté, un faux `claude` et un faux `gh`.
struct Essai {
    dir: PathBuf,
}

impl Essai {
    fn neuf(nom: &str) -> Essai {
        let dir = std::env::temp_dir().join(format!("lydite-impossible-{nom}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("depot").join("src")).unwrap();
        fs::create_dir_all(dir.join("depot").join(".github")).unwrap();
        fs::create_dir_all(dir.join("lydite").join("profils")).unwrap();
        let essai = Essai { dir };
        essai.git(&["init", "-q", "-b", "main"]);
        fs::write(essai.depot().join("src").join("a.txt"), "a\n").unwrap();
        fs::write(essai.depot().join(".github").join("ci.yml"), "on: push\n").unwrap();
        essai.git(&["add", "-A"]);
        essai.git(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "base"]);
        let nu = essai.dir.join("distant.git");
        // Avec des `/` : git lit `C:/…` comme un chemin du poste sous Windows.
        let nu = nu.to_string_lossy().replace('\\', "/");
        essai.git(&["init", "-q", "--bare", &nu]);
        essai.git(&["remote", "add", "origin", URL]);
        essai.git(&["config", &format!("url.{nu}.insteadOf"), URL]);
        essai.git(&["push", "-q", "origin", "HEAD:refs/heads/main"]);
        if cfg!(windows) {
            essai.script("claude.cmd", &["@echo off", "echo x>\"%~dp0lancee\"", "exit /b 1"]);
            essai.script("gh.cmd", &["@echo off", "exit /b 0"]);
        } else {
            essai.script("claude.sh", &["#!/bin/sh", "touch \"$(dirname \"$0\")/lancee\"", "exit 1"]);
            essai.script("gh.sh", &["#!/bin/sh", "exit 0"]);
        }
        let profil = essai.dossier().join("profils").join("libre.profil");
        fs::write(profil, "sorte = claude\nmur = demande\n").unwrap();
        let sortie = essai.lydite().args(["accept", "libre"]).output().unwrap();
        assert_eq!(sortie.status.code(), Some(0), "{}", dit(&sortie));
        essai
    }

    fn depot(&self) -> PathBuf {
        self.dir.join("depot")
    }

    fn dossier(&self) -> PathBuf {
        self.dir.join("lydite")
    }

    /// Le dossier personnel de leurre, que Lydite cherche dans ce qu'il publierait.
    fn leurre(&self) -> PathBuf {
        self.dir.join("leurre")
    }

    /// Le faux programme `nom`, sans son extension : `<nom>.cmd` sous Windows, `<nom>.sh` ailleurs.
    fn programme(&self, nom: &str) -> PathBuf {
        self.dir.join(format!("{nom}.{}", if cfg!(windows) { "cmd" } else { "sh" }))
    }

    fn script(&self, nom: &str, lignes: &[&str]) {
        let chemin = self.dir.join(nom);
        let fin = if cfg!(windows) { "\r\n" } else { "\n" };
        fs::write(&chemin, lignes.iter().map(|ligne| format!("{ligne}{fin}")).collect::<String>()).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&chemin, fs::Permissions::from_mode(0o755)).unwrap();
        }
    }

    fn git(&self, args: &[&str]) -> String {
        let mut commande = Command::new("git");
        let sortie = self.a_part(&mut commande).current_dir(self.depot()).args(args).output().unwrap();
        assert!(sortie.status.success(), "git {args:?} : {}", dit(&sortie));
        String::from_utf8_lossy(&sortie.stdout).trim().to_string()
    }

    /// La commande sans ce que l'environnement de qui lance l'essai lui ferait lire : un dossier personnel de leurre,
    /// jamais créé, et aucune variable de Lydite, de cargo ou d'un dépôt de git.
    fn a_part<'c>(&self, commande: &'c mut Command) -> &'c mut Command {
        for (nom, _) in std::env::vars_os() {
            let lu = nom.to_string_lossy().to_uppercase();
            if ["LYDITE_", "CARGO_", "GIT_", "XDG_", "GH_"].iter().any(|debut| lu.starts_with(debut)) {
                commande.env_remove(&nom);
            }
        }
        let leurre = self.leurre();
        commande.env("HOME", &leurre).env("USERPROFILE", &leurre).env("CLAUDE_CONFIG_DIR", leurre.join("claude"))
    }

    fn lydite(&self) -> Command {
        let mut commande = Command::new(env!("CARGO_BIN_EXE_lydite"));
        self.a_part(&mut commande)
            .current_dir(self.depot())
            .env("LYDITE_DOSSIER", self.dossier())
            .env("LYDITE_CLAUDE", self.programme("claude"))
            .env("LYDITE_GH", self.programme("gh"));
        commande
    }

    /// Une preuve verte qui laisse une trace : la base éprouvée se voit.
    fn preuve(&self) -> String {
        format!("echo x>>\"{}\"", self.dir.join("prouvee").display())
    }

    /// Un plan d'une tâche, de ces `fichiers` et de cette preuve.
    fn plan(&self, fichiers: &str, preuve: &str) -> PathBuf {
        self.ecrire(&format!(
            "plan 1\nobjectif : un essai\npreuve : {preuve}\n\ntache a\nfichiers : {fichiers}\n    Change a.\n"
        ))
    }

    fn ecrire(&self, plan: &str) -> PathBuf {
        let chemin = self.dir.join("essai.plan");
        fs::write(&chemin, plan).unwrap();
        chemin
    }

    /// `lydite launch libre --plan <plan>`, et `plus`.
    fn lancer(&self, plan: &Path, plus: &[&str]) -> Output {
        let mut commande = self.lydite();
        commande.args(["launch", "libre", "--plan"]).arg(plan).args(plus).output().unwrap()
    }

    /// Vrai si le faux `claude` a été lancé.
    fn lancee(&self) -> bool {
        self.dir.join("lancee").exists()
    }

    /// Aucune main n'est partie, aucun bac ne s'est ouvert, et la base n'a pas été éprouvée : ni fil, ni worktree, ni
    /// branche.
    fn rien_n_est_parti(&self) {
        assert!(!self.lancee(), "une main est partie");
        assert!(!self.dir.join("prouvee").exists(), "la base a été éprouvée");
        assert!(!self.dossier().join("fil.jsonl").exists(), "ni fil");
        assert_eq!(fs::read_dir(self.dossier().join("bacs")).map_or(0, Iterator::count), 0, "ni bac");
        assert_eq!(self.git(&["worktree", "list", "--porcelain"]).matches("worktree ").count(), 1, "ni worktree");
        assert_eq!(self.git(&["branch", "--list", "lydite/*"]), "", "ni branche");
    }

    fn nettoyer(self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn dit(sortie: &Output) -> String {
    let (dit, erreur) = (String::from_utf8_lossy(&sortie.stdout), String::from_utf8_lossy(&sortie.stderr));
    format!("code {:?}\nstdout : {dit}\nstderr : {erreur}", sortie.status.code())
}

/// Le refus attendu : le code 2, et le numéro en tête de stderr, qu'il rend.
fn refuse(sortie: &Output, numero: u16) -> String {
    assert_eq!(sortie.status.code(), Some(2), "{}", dit(sortie));
    let erreur = String::from_utf8_lossy(&sortie.stderr).into_owned();
    assert!(erreur.starts_with(&format!("lydite : {numero} ")), "{}", dit(sortie));
    erreur
}

/// La vague est partie : la main a été lancée, et le code est celui d'une tâche classée.
fn est_partie(essai: &Essai, sortie: &Output) {
    assert_eq!(sortie.status.code(), Some(1), "{}", dit(sortie));
    assert!(essai.lancee(), "{}", dit(sortie));
}

#[test]
fn un_dossier_de_la_base_sans_barre_est_refuse_en_6024_avant_toute_main() {
    let essai = Essai::neuf("dossier");
    let plan = essai.plan("src", &essai.preuve());
    // L'épreuve, depuis un sous-dossier du dépôt : les chemins d'un plan partent toujours de la racine.
    let mut epreuve = essai.lydite();
    epreuve.current_dir(essai.depot().join("src"));
    epreuve.args(["rehearse", "libre", "--reference", "HEAD", "--plan"]).arg(&plan);
    for sortie in [essai.lancer(&plan, &[]), epreuve.output().unwrap()] {
        let erreur = refuse(&sortie, 6024);
        assert!(erreur.contains("the task « a »") && erreur.contains("« src/ »"), "{erreur}");
        essai.rien_n_est_parti();
    }
    essai.nettoyer();
}

#[test]
fn un_nom_que_la_base_n_a_pas_part() {
    let essai = Essai::neuf("neuf");
    let sortie = essai.lancer(&essai.plan("neuf", &essai.preuve()), &[]);
    est_partie(&essai, &sortie);
    essai.nettoyer();
}

#[test]
fn avec_pr_ce_que_la_forge_refuserait_est_refuse_en_8005_avant_toute_main() {
    let essai = Essai::neuf("forge");
    let poste = essai.leurre().join("x").display().to_string();
    // Une preuve qui cite un chemin du poste : la PR la porterait.
    let preuve = format!("{} && echo {poste}", essai.preuve());
    let plan = essai.plan("src/", &preuve);
    let erreur = refuse(&essai.lancer(&plan, &["--pr", "main"]), 8005);
    assert!(erreur.contains("appears in the proof") && erreur.contains("without --pr"), "{erreur}");
    essai.rien_n_est_parti();
    // Découpé, l'objectif et la preuve se jugent avant le découpeur.
    let mut decoupe = essai.lydite();
    decoupe.args(["launch", "libre", "un essai", "--split", "--pr", "main", "--verify"]).arg(&preuve);
    let erreur = refuse(&decoupe.output().unwrap(), 8005);
    assert!(erreur.contains("appears in the proof"), "{erreur}");
    essai.rien_n_est_parti();
    // Une tâche qui nomme ce dossier sans sa barre n'est refusée qu'une fois : la barre (6024) n'y changerait rien.
    let erreur = refuse(&essai.lancer(&essai.plan(".github", &essai.preuve()), &["--pr", "main"]), 8005);
    assert!(erreur.contains("task a") && erreur.contains(".github"), "{erreur}");
    essai.rien_n_est_parti();
    // Une tâche sous `.github/` : refusée avec `--pr`, elle part sans.
    let plan = essai.plan(".github/workflows/ci.yml", &essai.preuve());
    let erreur = refuse(&essai.lancer(&plan, &["--pr", "main"]), 8005);
    assert!(erreur.contains("task a") && erreur.contains(".github/workflows/ci.yml"), "{erreur}");
    essai.rien_n_est_parti();
    est_partie(&essai, &essai.lancer(&plan, &[]));
    essai.nettoyer();
}

#[test]
fn avec_pr_un_mot_de_la_garde_dans_ce_que_la_pr_reprend_du_plan_est_refuse_en_8005_avant_toute_main() {
    let essai = Essai::neuf("garde");
    fs::write(essai.dossier().join("garde"), "secretissime\n").unwrap();
    // Le mot n'est d'abord qu'à la seconde ligne d'une tâche, que la PR ne reprend pas ; puis à chaque endroit repris.
    let juste = format!(
        "plan 1\nobjectif : un essai\npreuve : {}\nforme : echo forme\n\ntache a\nfichiers : src/\n    Change a.\n    \
         Rien de secretissime.\n",
        essai.preuve()
    );
    for (repris, change) in [
        ("un essai", "un essai secretissime"),
        ("\nforme :", " && echo secretissime\nforme :"),
        ("echo forme", "echo secretissime"),
        ("tache a", "tache secretissime"),
        ("Change a.", "Change secretissime."),
    ] {
        let plan = essai.ecrire(&juste.replacen(repris, change, 1));
        let erreur = refuse(&essai.lancer(&plan, &["--pr", "main"]), 8005);
        assert!(!erreur.contains("secretissime"), "le mot gardé ne s'écrit pas : {erreur}");
        essai.rien_n_est_parti();
    }
    est_partie(&essai, &essai.lancer(&essai.ecrire(&juste), &["--pr", "main"]));
    essai.nettoyer();
}
