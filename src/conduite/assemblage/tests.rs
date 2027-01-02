use super::*;
use crate::branchements::bac::{bac, sans_claude};
use crate::coeur::empreinte::{hex, sha256};
use crate::essais::{BUTEES_DU_RELECTEUR, depot, ecrire, etat_de_claude, git, lier, pour_sh, racine, script};
use std::fs;
use std::process::Command;
use std::time::Duration;

const DELAI: Duration = Duration::from_secs(30);

/// La preuve de la vague : verte tant qu'aucun fichier `rouge` n'est là, rouge et bavarde ensuite. Elle ne lance
/// pas git.
const PREUVE: &str = if cfg!(windows) {
    "if exist rouge (echo rouge vue& exit 1) else (echo vert)"
} else {
    "if [ -f rouge ]; then echo rouge vue; exit 1; fi; echo vert"
};

/// Une racine neuve à ce test : elle, le dépôt visé, le dossier de Kraken (que le premier geste crée) et la base.
fn vise(nom: &str) -> (PathBuf, PathBuf, PathBuf, String) {
    let racine = racine(nom);
    let (depot, kraken) = (depot(&racine), racine.join("lydite"));
    let base = git(&depot, &["rev-parse", "HEAD"]);
    (racine, depot, kraken, base)
}

/// Comme [`vise`], mais la base suit `src/a.txt`, `src/b.txt` et `doc/c.txt`, et ignore `target/`.
fn vise_avec_fichiers(nom: &str) -> (PathBuf, PathBuf, PathBuf, String) {
    let (racine, depot, kraken, _) = vise(nom);
    for (chemin, contenu) in
        [("src/a.txt", "a\n"), ("src/b.txt", "b\n"), ("doc/c.txt", "c\n"), (".gitignore", "target/\n")]
    {
        ecrire(&depot, chemin, contenu);
    }
    git(&depot, &["add", "-A"]);
    git(&depot, &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "fichiers"]);
    let base = git(&depot, &["rev-parse", "HEAD"]);
    (racine, depot, kraken, base)
}

/// Comme [`vise`], mais la base suit un `.claude/settings.json`, que la main peut réécrire après `sans_claude`.
fn vise_avec_claude_suivi(nom: &str) -> (PathBuf, PathBuf, PathBuf, String) {
    let (racine, depot, kraken, _) = vise(nom);
    ecrire(&depot, ".claude/settings.json", "{}");
    git(&depot, &["add", "-A"]);
    git(&depot, &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "réglage suivi"]);
    let base = git(&depot, &["rev-parse", "HEAD"]);
    (racine, depot, kraken, base)
}

/// `chemins_changes` d'un profil sans chemin protégé : les tests qui ne parlent pas des butées d'un chemin protégé
/// n'ont rien à lui passer. Ce nom masque celui de `super`, que les tests de butées appellent par `super::`.
fn chemins_changes(bac: &Path, depart: &str) -> Result<Vec<String>, Refus> {
    super::chemins_changes(bac, depart, &[])
}

/// `fichiers_tenus` d'un profil sans chemin protégé, comme [`chemins_changes`].
fn fichiers_tenus(bac: &Path, depart: &str, id: &str, fichiers: &[String]) -> Result<(), Refus> {
    super::fichiers_tenus(bac, depart, id, fichiers, &[])
}

/// Ces chemins, en liste de textes.
fn chemins(chemins: &[&str]) -> Vec<String> {
    chemins.iter().map(|chemin| chemin.to_string()).collect()
}

fn profil() -> Profil {
    Profil::faux(vec!["lydite-main-inutile".into()], DELAI)
}

/// Le bac de la tâche `id`, posé par le test sur `depart`, où la main a écrit `fichiers` (chemin, contenu).
fn prise(depot: &Path, kraken: &Path, id: &str, depart: &str, fichiers: &[(&str, &str)]) -> PathBuf {
    let bac = bac(depot, kraken, id, depart).unwrap();
    for (chemin, contenu) in fichiers {
        ecrire(&bac, chemin, contenu);
    }
    bac
}

/// Les fichiers d'un commit, triés.
fn fichiers(depot: &Path, commit: &str) -> Vec<String> {
    git(depot, &["ls-tree", "-r", "--name-only", commit]).lines().map(str::to_string).collect()
}

/// Les noms de ce que contient un dossier, triés.
fn noms(dir: &Path) -> Vec<String> {
    let mut noms: Vec<String> =
        fs::read_dir(dir).unwrap().map(|entree| entree.unwrap().file_name().to_string_lossy().into_owned()).collect();
    noms.sort();
    noms
}

/// Les journaux de la preuve, `verif-*.tmp`, qui restent sous `dir`, à toute profondeur.
fn journaux(dir: &Path) -> Vec<PathBuf> {
    let mut restes = Vec::new();
    for entree in fs::read_dir(dir).unwrap() {
        let chemin = entree.unwrap().path();
        let nom = chemin.file_name().unwrap().to_string_lossy().into_owned();
        if chemin.is_dir() {
            restes.extend(journaux(&chemin));
        } else if nom.starts_with("verif-") && nom.ends_with(".tmp") {
            restes.push(chemin);
        }
    }
    restes
}

/// Le worktree de la vague `v` : à sa tête, détaché et propre ?
fn a_sa_tete(kraken: &Path, tete: &str) {
    let worktree = kraken.join("bacs").join("vague-v");
    assert_eq!(git(&worktree, &["rev-parse", "HEAD"]), tete);
    assert_eq!(git(&worktree, &["branch", "--show-current"]), "", "détaché");
    assert_eq!(git(&worktree, &["status", "--porcelain", "--untracked-files=all"]), "", "propre");
    let fusion =
        Command::new("git").current_dir(&worktree).args(["rev-parse", "-q", "--verify", "MERGE_HEAD"]).output();
    assert!(!fusion.unwrap().status.success(), "aucune fusion en cours");
}

#[test]
fn retirer_la_vague_efface_son_temporaire() {
    let (racine, depot, kraken, base) = vise("retrait-temporaire");
    let profil = profil();
    let assemblage = ouvrir(&depot, &kraken, &profil, "v", &base, PREUVE).unwrap();
    let temporaire = temporaire_de(&kraken.join("bacs").join("vague-v")).unwrap();
    ecrire(&temporaire, "reste.txt", "r");
    assemblage.retirer().unwrap();
    assert!(!kraken.join("bacs").join("vague-v").exists());
    assert!(!temporaire.exists());
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn eprouver_la_base_efface_son_temporaire() {
    let (racine, depot, kraken, base) = vise("base-temporaire");
    // Sous un mur exigé, par un faux srt qui le tient, le rejeu de la preuve crée le dossier temporaire du worktree.
    let mut exige = crate::coeur::profil::lire("essai", "sorte = claude\nmur = exige\n", None, None).unwrap();
    exige.borner(&kraken, &depot.join(".git"), None, None, None).unwrap();
    exige.avec_srt(crate::essais::faux_srt(&racine, true));
    fs::create_dir_all(&kraken).unwrap();
    eprouver_la_base(&depot, &kraken, &exige, &base, "exit 0").unwrap();
    assert!(racine.join("srt").join("forme.txt").is_file(), "la preuve est passée par srt");
    assert_eq!(noms(&kraken.join("bacs")), Vec::<String>::new());
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn deux_taches_disjointes_s_assemblent() {
    let (racine, depot, kraken, base) = vise("disjointes");
    let profil = profil();
    let mut assemblage = ouvrir(&depot, &kraken, &profil, "v", &base, PREUVE).unwrap();
    assert_eq!((assemblage.branche(), assemblage.tete()), ("lydite/vague-v", base.as_str()));
    assert_eq!(git(&depot, &["rev-parse", "lydite/vague-v"]), base);
    a_sa_tete(&kraken, &base);
    let mut notes = Vec::new();
    for (k, id, fichier) in [(1, "a", "a.txt"), (2, "b", "b.txt")] {
        let bac = prise(&depot, &kraken, id, &base, &[(fichier, id)]);
        let (verif, issue) = assemblage.fusionner(&bac, &base, id, None, k, |sha, verif| {
            notes.push((sha.to_string(), verif.trim().to_string()));
            Ok(())
        });
        let sha = issue.unwrap();
        assert_eq!(verif.as_deref().map(str::trim), Some("vert"));
        // La branche avance sur la fusion notée, dont le gel est le second parent ; le worktree la suit.
        assert_eq!((assemblage.tete(), git(&depot, &["rev-parse", "lydite/vague-v"])), (sha.as_str(), sha.clone()));
        assert_eq!(notes.last(), Some(&(sha.clone(), "vert".to_string())));
        for commit in [sha.clone(), format!("{sha}^2")] {
            assert_eq!(git(&depot, &["log", "-1", "--format=%s", &commit]), id);
        }
        a_sa_tete(&kraken, &sha);
    }
    assert_eq!(notes.len(), 2);
    assert_eq!(fichiers(&depot, "lydite/vague-v"), ["a.txt", "b.txt"]);
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn le_gel_et_la_fusion_ne_portent_que_l_id() {
    let (racine, depot, kraken, base) = vise("id-seul");
    // Le worktree de la vague lit la configuration du dépôt : merge.log y ajouterait la liste des commits fusionnés.
    git(&depot, &["config", "merge.log", "true"]);
    let profil = profil();
    let mut assemblage = ouvrir(&depot, &kraken, &profil, "v", &base, "exit 0").unwrap();
    // L'objectif n'entre plus dans l'assemblage : le texte du découpeur ne vit que dans le travail du bac.
    let bac = prise(&depot, &kraken, "t", &base, &[("TEXTE-DU-DECOUPEUR.txt", "TEXTE-DU-DECOUPEUR")]);
    let sha = assemblage.fusionner(&bac, &base, "t", None, 1, |_, _| Ok(())).1.unwrap();
    for commit in [sha.clone(), format!("{sha}^2")] {
        let message = git(&depot, &["log", "-1", "--format=%B", &commit]);
        assert_eq!(message.trim(), "t", "{commit}");
        assert_eq!(git(&depot, &["log", "-1", "--format=%s", &commit]), "t", "{commit}");
    }
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn un_conflit_laisse_la_vague_a_sa_tete() {
    let (racine, depot, kraken, base) = vise("conflit");
    let profil = profil();
    let mut assemblage = ouvrir(&depot, &kraken, &profil, "v", &base, PREUVE).unwrap();
    let premiere = prise(&depot, &kraken, "a", &base, &[("commun.txt", "a\n"), ("a.txt", "a")]);
    let tete = assemblage.fusionner(&premiere, &base, "a", None, 1, |_, _| Ok(())).1.unwrap();
    // La seconde écrit le même fichier autrement : elle n'entre pas, et la vague reste à sa tête.
    let seconde = prise(&depot, &kraken, "b", &base, &[("commun.txt", "b\n"), ("b.txt", "b")]);
    let mut notee = false;
    let (verif, issue) = assemblage.fusionner(&seconde, &base, "b", None, 2, |_, _| {
        notee = true;
        Ok(())
    });
    let refus = issue.unwrap_err();
    assert_eq!(refus.code, Code::Conflit);
    assert_eq!(refus.preuve, format!("the merge of b on head {tete} is in conflict: commun.txt"));
    assert!(!refus.correction.trim().is_empty());
    assert_eq!((verif, notee), (None, false), "ni preuve rejouée, ni note");
    assert_eq!((assemblage.tete(), git(&depot, &["rev-parse", "lydite/vague-v"])), (tete.as_str(), tete.clone()));
    a_sa_tete(&kraken, &tete);
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn une_preuve_rouge_ne_fait_pas_avancer_la_branche() {
    let (racine, depot, kraken, base) = vise("rouge");
    let profil = profil();
    let mut assemblage = ouvrir(&depot, &kraken, &profil, "v", &base, PREUVE).unwrap();
    let bac = prise(&depot, &kraken, "r", &base, &[("rouge", "r")]);
    let (verif, issue) =
        assemblage.fusionner(&bac, &base, "r", None, 1, |_, _| panic!("une preuve rouge ne se note pas"));
    let refus = issue.unwrap_err();
    assert_eq!(refus.code, Code::PreuveRouge);
    assert!(refus.preuve.starts_with("the wave's proof, replayed after the merge of r: "), "{refus}");
    assert_eq!(verif.as_deref().map(str::trim), Some("rouge vue"), "le verif de la preuve rouge");
    assert_eq!(refus.correction, CORRECTION_DE_LA_PREUVE_ROUGE);
    assert_eq!((assemblage.tete(), git(&depot, &["rev-parse", "lydite/vague-v"])), (base.as_str(), base.clone()));
    a_sa_tete(&kraken, &base);
    let _ = fs::remove_dir_all(&racine);
}

/// Rend le dépôt visé hostile, par sa configuration locale : ses crochets `pre-commit` (qui sort en 1),
/// `post-checkout` et `reference-transaction` ajoutent leur nom au témoin des crochets ; `core.fsmonitor` nomme un
/// programme qui écrit le sien ; `commit.gpgsign` vaut true, avec un `gpg.program` absent ; `user.name` et
/// `user.email` nomment un autre que Kraken. Rend les deux témoins.
fn hostile(racine: &Path, depot: &Path) -> (PathBuf, PathBuf) {
    let (crochets, temoin) = (depot.join(".git").join("hooks"), racine.join("crochets.txt"));
    let (programme, temoin_du_moniteur) = (racine.join("fsmonitor.sh"), racine.join("fsmonitor.txt"));
    for (nom, fin) in [("pre-commit", "\nexit 1"), ("post-checkout", ""), ("reference-transaction", "")] {
        script(&crochets.join(nom), &format!("echo {nom} >> '{}'{fin}", pour_sh(&temoin)));
    }
    script(&programme, &format!("echo fsmonitor >> '{}'", pour_sh(&temoin_du_moniteur)));
    let reglages = [
        ("core.hooksPath", pour_sh(&crochets)),
        ("core.fsmonitor", pour_sh(&programme)),
        ("commit.gpgsign", "true".into()),
        ("gpg.program", pour_sh(&racine.join("gpg-absent"))),
        ("user.name", "autre".into()),
        ("user.email", "autre@exemple.invalid".into()),
    ];
    for (cle, valeur) in reglages {
        git(depot, &["config", cle, &valeur]);
    }
    (temoin, temoin_du_moniteur)
}

#[test]
fn le_gel_et_la_fusion_portent_l_identite_de_kraken() {
    let (racine, depot, kraken, base) = vise("identite");
    hostile(&racine, &depot);
    let profil = profil();
    let mut assemblage = ouvrir(&depot, &kraken, &profil, "v", &base, "exit 0").unwrap();
    let bac = prise(&depot, &kraken, "t", &base, &[("travail.txt", "fait")]);
    let sha = assemblage.fusionner(&bac, &base, "t", None, 1, |_, _| Ok(())).1.unwrap();
    // La fusion et le gel, son second parent : auteur et committeur Kraken, sans signature, malgré user.name,
    // user.email et commit.gpgsign du dépôt visé.
    assert_eq!(git(&depot, &["rev-parse", &format!("{sha}^1")]), base);
    for commit in [sha.clone(), format!("{sha}^2")] {
        let qui = git(&depot, &["log", "-1", "--format=%an <%ae>|%cn <%ce>|%s", &commit]);
        assert_eq!(qui, "lydite <lydite@invalid>|lydite <lydite@invalid>|t", "{commit}");
        let brut = git(&depot, &["cat-file", "commit", &commit]);
        assert!(!brut.contains("gpgsig"), "{commit} n'est pas signé : {brut}");
    }
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn aucun_geste_de_la_vague_ne_joue_un_crochet_du_depot() {
    let (racine, depot, kraken, base) = vise("crochets");
    let (crochets, moniteur) = hostile(&racine, &depot);
    // Les témoins marchent : pre-commit fait échouer un commit ordinaire, un worktree ordinaire joue post-checkout
    // et reference-transaction, un git status ordinaire lance le programme de core.fsmonitor.
    let ordinaire = Command::new("git").current_dir(&depot).args(["commit", "-q", "--allow-empty", "-m", "o"]).output();
    assert!(!ordinaire.unwrap().status.success(), "pre-commit refuse le commit ordinaire");
    let bac = racine.join("bac");
    git(&depot, &["worktree", "add", "-q", "-b", "temoin", &bac.to_string_lossy(), &base]);
    git(&depot, &["status"]);
    let joues = fs::read_to_string(&crochets).unwrap();
    for nom in ["pre-commit", "post-checkout", "reference-transaction"] {
        assert!(joues.contains(nom), "{nom} joue d'ordinaire : {joues:?}");
    }
    assert_ne!(fs::read_to_string(&moniteur).unwrap(), "", "core.fsmonitor joue d'ordinaire");
    ecrire(&bac, "travail.txt", "fait");
    // La fenêtre, de la remise à vide des témoins à leur lecture : seule la vague y joue git. Sa preuve ne le lance
    // pas.
    fs::write(&crochets, "").unwrap();
    fs::write(&moniteur, "").unwrap();
    let profil = profil();
    let mut assemblage = ouvrir(&depot, &kraken, &profil, "v", &base, "exit 0").unwrap();
    let (_, issue) = assemblage.fusionner(&bac, &base, "t", None, 1, |_, _| Ok(()));
    let temoins = (fs::read_to_string(&crochets).unwrap(), fs::read_to_string(&moniteur).unwrap());
    assert_eq!(temoins, (String::new(), String::new()), "ni ouvrir, ni le gel, ni la fusion, ni update-ref");
    let sha = issue.unwrap();
    assert_eq!(git(&depot, &["rev-parse", "lydite/vague-v"]), sha);
    assert_eq!(fichiers(&depot, &sha), ["travail.txt"]);
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn un_bac_sans_changement_s_assemble_sans_commit() {
    let (racine, depot, kraken, base) = vise("sans-changement");
    let profil = profil();
    let mut assemblage = ouvrir(&depot, &kraken, &profil, "v", &base, PREUVE).unwrap();
    let bac = prise(&depot, &kraken, "t", &base, &[]);
    let mut notee = None;
    let (_, issue) = assemblage.fusionner(&bac, &base, "t", None, 1, |sha, _| {
        notee = Some(sha.to_string());
        Ok(())
    });
    // Assemblée et notée sur la tête, qui ne bouge pas : ni gel, ni fusion.
    assert_eq!(issue.unwrap(), base);
    assert_eq!(notee, Some(base.clone()));
    assert_eq!(git(&bac, &["rev-parse", "HEAD"]), base, "aucun commit dans le bac");
    assert_eq!(git(&depot, &["rev-parse", "lydite/vague-v"]), base, "ni dans la branche");
    a_sa_tete(&kraken, &base);
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn un_bac_qui_a_change_de_branche_s_assemble_avec_son_travail() {
    let (racine, depot, kraken, base) = vise("autre-branche");
    let profil = profil();
    let mut assemblage = ouvrir(&depot, &kraken, &profil, "v", &base, PREUVE).unwrap();
    let bac = prise(&depot, &kraken, "t", &base, &[("commite.txt", "1")]);
    // La main quitte sa branche, commite sur une autre, et laisse un fichier de plus.
    git(&bac, &["switch", "-q", "-c", "ailleurs"]);
    git(&bac, &["add", "commite.txt"]);
    git(&bac, &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "commit de la main"]);
    ecrire(&bac, "laisse.txt", "2");
    let sha = assemblage.fusionner(&bac, &base, "t", None, 1, |_, _| Ok(())).1.unwrap();
    assert_eq!(fichiers(&depot, &sha), ["commite.txt", "laisse.txt"]);
    // La fusion a pris le HEAD du bac, gelé sur `ailleurs` ; la branche du bac n'a pas bougé.
    assert_eq!(git(&depot, &["rev-parse", &format!("{sha}^2")]), git(&depot, &["rev-parse", "ailleurs"]));
    assert_eq!(git(&depot, &["rev-parse", "lydite/t"]), base);
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn un_bac_qui_touche_claude_n_est_pas_fige() {
    let (racine, depot, kraken, base) = vise("claude");
    let profil = profil();
    let mut assemblage = ouvrir(&depot, &kraken, &profil, "v", &base, PREUVE).unwrap();
    let bac = prise(&depot, &kraken, "t", &base, &[("travail.txt", "fait"), (".claude/settings.json", "{}")]);
    let (verif, issue) = assemblage.fusionner(&bac, &base, "t", None, 1, |_, _| panic!("rien ne se note"));
    let refus = issue.unwrap_err();
    assert_eq!((refus.code, verif), (Code::ClaudeTouche, None));
    assert!(refus.preuve.ends_with(": .claude/settings.json"), "{refus}");
    // Ni figé (aucun commit, rien d'ajouté), ni assemblé : la branche à sa tête.
    assert_eq!(git(&bac, &["rev-parse", "HEAD"]), base);
    assert_eq!(git(&bac, &["diff", "--cached", "--name-only"]), "");
    assert_eq!((assemblage.tete(), git(&depot, &["rev-parse", "lydite/vague-v"])), (base.as_str(), base.clone()));
    a_sa_tete(&kraken, &base);
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn un_claude_commite_puis_ote_n_est_ni_fige_ni_fusionne() {
    let (racine, depot, kraken, base) = vise("claude-commite");
    let profil = profil();
    let mut assemblage = ouvrir(&depot, &kraken, &profil, "v", &base, PREUVE).unwrap();
    let bac = prise(&depot, &kraken, "t", &base, &[("travail.txt", "fait"), (".claude/settings.json", "{}")]);
    // La main commite le travail et le réglage, puis ôte le réglage par un simple effacement que le gel commiterait :
    // l'arbre du bac n'a plus de .claude, mais la fusion ferait entrer dans la branche le commit qui le porte.
    git(&bac, &["add", "-A"]);
    git(&bac, &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "commit de la main"]);
    fs::remove_file(bac.join(".claude/settings.json")).unwrap();
    let (verif, issue) = assemblage.fusionner(&bac, &base, "t", None, 1, |_, _| panic!("rien ne se note"));
    let refus = issue.unwrap_err();
    assert_eq!((refus.code, verif), (Code::ClaudeTouche, None));
    assert!(refus.preuve.ends_with(": .claude/settings.json"), "{refus}");
    // Ni figé (le bac n'a que le commit de la main, et l'effacement n'est pas ajouté), ni assemblé : la branche à sa
    // tête.
    assert_eq!(git(&bac, &["rev-list", "--count", &format!("{base}..HEAD")]), "1");
    assert_eq!(git(&bac, &["diff", "--cached", "--name-only"]), "");
    assert_eq!((assemblage.tete(), git(&depot, &["rev-parse", "lydite/vague-v"])), (base.as_str(), base.clone()));
    a_sa_tete(&kraken, &base);
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn un_claude_ecrit_apres_sans_claude_est_le_refus_7006_au_gel() {
    let (racine, depot, kraken, base) = vise_avec_claude_suivi("claude-apres-sans-claude");
    let profil = profil();
    let assemblage = ouvrir(&depot, &kraken, &profil, "v", &base, PREUVE).unwrap();
    // La main a rendu sa tentative, `sans_claude` a passé, puis un processus qu'elle a laissé derrière elle réécrit le
    // réglage suivi de la base : le gel le prendrait. Avec des `fichiers`, `chemins_geles` écarte tout `.claude` et le
    // laisserait passer ; sans, il ne tourne même pas.
    let avec_fichiers = prise(&depot, &kraken, "a", &base, &[("src/a.txt", "a\n")]);
    assert_eq!(sans_claude(&avec_fichiers, &base), Ok(()), "sans_claude passe avant l'écriture");
    ecrire(&avec_fichiers, ".claude/settings.json", r#"{"hooks":{}}"#);
    let permis = chemins(&["src/"]);
    let (Jouees { verif, .. }, issue) = assemblage.assembler(
        &avec_fichiers,
        &base,
        "a",
        Some(&permis),
        1,
        &[],
        &[],
        |_| Ok(()),
        |_, _| Ok(()),
        |_, _| panic!("un .claude au gel ne se note pas"),
    );
    let refus = issue.unwrap_err();
    assert_eq!((refus.code, verif), (Code::ClaudeTouche, None));
    assert!(refus.preuve.ends_with(r#": ".claude/settings.json""#), "{refus}");
    assert!(refus.correction.contains("the merge did not happen"), "{refus}");
    // Le gel a eu lieu et porte le chemin ; ni fusion, ni note : la branche et le worktree restent à leur tête.
    assert_eq!(git(&avec_fichiers, &["rev-list", "--count", &format!("{base}..HEAD")]), "1");
    assert_eq!((assemblage.tete(), git(&depot, &["rev-parse", "lydite/vague-v"])), (base.as_str(), base.clone()));
    a_sa_tete(&kraken, &base);
    // Sans `fichiers`, le gel est jugé de même : une vague sans plan reste fermée à ce `.claude`.
    let sans_fichiers = prise(&depot, &kraken, "b", &base, &[("b.txt", "b")]);
    assert_eq!(sans_claude(&sans_fichiers, &base), Ok(()), "sans_claude passe avant l'écriture");
    ecrire(&sans_fichiers, ".claude/settings.json", r#"{"hooks":{}}"#);
    let (Jouees { verif, .. }, issue) = assemblage.assembler(
        &sans_fichiers,
        &base,
        "b",
        None,
        2,
        &[],
        &[],
        |_| Ok(()),
        |_, _| Ok(()),
        |_, _| panic!("un .claude au gel ne se note pas"),
    );
    let refus = issue.unwrap_err();
    assert_eq!((refus.code, verif), (Code::ClaudeTouche, None));
    assert!(refus.preuve.ends_with(r#": ".claude/settings.json""#), "{refus}");
    assert_eq!(git(&sans_fichiers, &["rev-list", "--count", &format!("{base}..HEAD")]), "1");
    assert_eq!((assemblage.tete(), git(&depot, &["rev-parse", "lydite/vague-v"])), (base.as_str(), base.clone()));
    a_sa_tete(&kraken, &base);
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn un_claude_commite_puis_ote_apres_sans_claude_est_le_refus_7006_au_gel() {
    let (racine, depot, kraken, base) = vise("claude-commite-puis-ote");
    let profil = profil();
    let assemblage = ouvrir(&depot, &kraken, &profil, "v", &base, PREUVE).unwrap();
    // Après `sans_claude`, un processus resté derrière la main crée un `.claude`, le commite, puis l'ôte : l'arbre du
    // gel vaudra celui de la base, mais son histoire porte le commit, et la fusion l'apporterait à la branche.
    let avec_fichiers = prise(&depot, &kraken, "a", &base, &[("src/a.txt", "a\n")]);
    assert_eq!(sans_claude(&avec_fichiers, &base), Ok(()), "sans_claude passe avant le commit");
    ecrire(&avec_fichiers, ".claude/settings.json", r#"{"hooks":{}}"#);
    commiter(&avec_fichiers);
    fs::remove_file(avec_fichiers.join(".claude/settings.json")).unwrap();
    let permis = chemins(&["src/"]);
    let (Jouees { verif, .. }, issue) = assemblage.assembler(
        &avec_fichiers,
        &base,
        "a",
        Some(&permis),
        1,
        &[],
        &[],
        |_| Ok(()),
        |_, _| Ok(()),
        |_, _| panic!("un .claude au gel ne se note pas"),
    );
    let refus = issue.unwrap_err();
    assert_eq!((refus.code, verif), (Code::ClaudeTouche, None));
    assert!(refus.preuve.ends_with(r#": ".claude/settings.json""#), "{refus}");
    // Le gel a eu lieu : son arbre ne dit plus rien de `.claude`, mais son histoire le porte.
    assert_eq!(git(&avec_fichiers, &["rev-list", "--count", &format!("{base}..HEAD")]), "2");
    assert_eq!(git(&avec_fichiers, &["diff", "--name-only", &base, "HEAD", "--", ".claude"]), "");
    assert!(
        git(&avec_fichiers, &["log", "--format=", "--name-only", &format!("{base}..HEAD"), "--", ".claude"])
            .contains(".claude/settings.json")
    );
    assert_eq!((assemblage.tete(), git(&depot, &["rev-parse", "lydite/vague-v"])), (base.as_str(), base.clone()));
    a_sa_tete(&kraken, &base);
    // Sans `fichiers`, le même commit puis le même retrait : l'histoire est jugée de même.
    let sans_fichiers = prise(&depot, &kraken, "b", &base, &[("b.txt", "b")]);
    assert_eq!(sans_claude(&sans_fichiers, &base), Ok(()), "sans_claude passe avant le commit");
    ecrire(&sans_fichiers, ".claude/settings.json", r#"{"hooks":{}}"#);
    commiter(&sans_fichiers);
    fs::remove_file(sans_fichiers.join(".claude/settings.json")).unwrap();
    let (Jouees { verif, .. }, issue) = assemblage.assembler(
        &sans_fichiers,
        &base,
        "b",
        None,
        2,
        &[],
        &[],
        |_| Ok(()),
        |_, _| Ok(()),
        |_, _| panic!("un .claude au gel ne se note pas"),
    );
    let refus = issue.unwrap_err();
    assert_eq!((refus.code, verif), (Code::ClaudeTouche, None));
    assert!(refus.preuve.ends_with(r#": ".claude/settings.json""#), "{refus}");
    assert_eq!(git(&sans_fichiers, &["diff", "--name-only", &base, "HEAD", "--", ".claude"]), "");
    assert_eq!((assemblage.tete(), git(&depot, &["rev-parse", "lydite/vague-v"])), (base.as_str(), base.clone()));
    a_sa_tete(&kraken, &base);
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn le_gel_laisse_l_etat_de_claude_code_hors_de_la_branche() {
    let (racine, depot, kraken, base) = vise("etat");
    let profil = profil();
    let mut assemblage = ouvrir(&depot, &kraken, &profil, "v", &base, PREUVE).unwrap();
    let bac = prise(&depot, &kraken, "t", &base, &[("travail.txt", "fait"), ("sous/travail.txt", "fait")]);
    etat_de_claude(&bac);
    let sha = assemblage.fusionner(&bac, &base, "t", None, 1, |_, _| Ok(())).1.unwrap();
    // La tâche est assemblée, sans rien de l'état de Claude Code : ni ses fichiers, ni ses sous-agents en dépôts
    // imbriqués. Cet état reste dans le bac, hors de git.
    assert_eq!(git(&depot, &["rev-parse", "lydite/vague-v"]), sha);
    assert_eq!(fichiers(&depot, &sha), ["sous/travail.txt", "travail.txt"]);
    let arbre = git(&depot, &["ls-tree", "-r", &sha]);
    assert!(!arbre.lines().any(|entree| entree.starts_with("160000")), "aucun dépôt imbriqué : {arbre}");
    assert!(bac.join(".claude/worktrees/x/f").is_file() && bac.join("sous/.claude/worktrees/y/f").is_file());
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn une_fusion_non_notee_est_defaite() {
    let (racine, depot, kraken, base) = vise("non-notee");
    let profil = profil();
    let mut assemblage = ouvrir(&depot, &kraken, &profil, "v", &base, PREUVE).unwrap();
    let bac = prise(&depot, &kraken, "t", &base, &[("travail.txt", "fait")]);
    let fil = "note au fil /lydite/fil.jsonl : disque plein";
    let (verif, issue) = assemblage.fusionner(&bac, &base, "t", None, 1, |_, _| Err(io::Error::other(fil)));
    let refus = issue.unwrap_err();
    assert_eq!(refus.code, Code::FilInjoignable);
    assert!(refus.preuve.starts_with("the merge of t (") && refus.preuve.ends_with(fil), "le fil : {refus}");
    assert!(!refus.correction.trim().is_empty());
    assert_eq!(verif.as_deref().map(str::trim), Some("vert"), "la preuve a tourné");
    // Défaite : la branche et le worktree de la vague à la base, sans le travail ; l'assemblage reste ouvert.
    assert_eq!((assemblage.tete(), git(&depot, &["rev-parse", "lydite/vague-v"])), (base.as_str(), base.clone()));
    a_sa_tete(&kraken, &base);
    assert_eq!(assemblage.fermeture, None);
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn un_retour_rate_ferme_l_assemblage() {
    let (racine, depot, kraken, base) = vise("retour");
    let profil = profil();
    let mut assemblage = ouvrir(&depot, &kraken, &profil, "v", &base, PREUVE).unwrap();
    let worktree = kraken.join("bacs").join("vague-v");
    let verrou = PathBuf::from(git(&worktree, &["rev-parse", "--absolute-git-dir"])).join("index.lock");
    // La note rate après avoir posé index.lock dans le git-dir du worktree de la vague : le retour qui défait la
    // fusion ne peut pas se faire.
    let bac = prise(&depot, &kraken, "a", &base, &[("a.txt", "a")]);
    let (_, issue) = assemblage.fusionner(&bac, &base, "a", None, 1, |_, _| {
        fs::write(&verrou, "").unwrap();
        Err(io::Error::other("note ratée"))
    });
    let refus = issue.unwrap_err();
    assert_eq!(refus.code, Code::AssemblageFerme);
    assert!(refus.preuve.starts_with(&format!("the wave's worktree does not return to its head {base}")), "{refus}");
    assert!(refus.preuve.contains("7012 vague.fil_injoignable") && refus.preuve.contains("git reset"), "{refus}");
    assert!(refus.preuve.contains(": 128)"), "reset --hard sort en 128 : {refus}");
    assert!(!refus.correction.trim().is_empty());
    // Fermé : la prise suivante est refusée d'emblée, et la branche est restée à sa tête.
    let suivante = prise(&depot, &kraken, "b", &base, &[("b.txt", "b")]);
    let (verif, issue) = assemblage.fusionner(&suivante, &base, "b", None, 2, |_, _| panic!("rien ne se note"));
    let refus = issue.unwrap_err();
    assert_eq!((refus.code, verif), (Code::AssemblageFerme, None));
    assert!(refus.preuve.starts_with("the assembly of wave v is closed, and b does not enter it: "), "{refus}");
    assert_eq!(git(&depot, &["rev-parse", "lydite/vague-v"]), base);
    assert_eq!(git(&suivante, &["rev-parse", "HEAD"]), base, "la suivante n'est pas figée");
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn une_base_rouge_n_ouvre_rien() {
    let (racine, depot, kraken, base) = vise("base-rouge");
    let rouge = if cfg!(windows) { "echo base rouge& exit 1" } else { "echo base rouge; exit 1" };
    let Err(refus) = ouvrir(&depot, &kraken, &profil(), "v", &base, rouge) else { panic!("une base rouge s'ouvre") };
    assert_eq!(refus.code, Code::BaseRouge);
    assert!(refus.preuve.starts_with(&format!("the wave's proof, played on the base {base}: ")), "{refus}");
    assert!(refus.preuve.contains("base rouge"), "la sortie de la preuve : {refus}");
    // La correction dit où la preuve se joue, ce qu'elle ne voit pas, et comment réparer.
    for mot in ["at the root", "not committed", "not pushed", ".gitignore", "`reseau`", "`lecture`", "--plan"] {
        assert!(refus.correction.contains(mot), "{mot} : {refus}");
    }
    // Ni worktree, ni branche, ni journal.
    assert!(!kraken.join("bacs").join("vague-v").exists());
    assert_eq!(git(&depot, &["worktree", "list", "--porcelain"]).matches("worktree ").count(), 1);
    assert_eq!(git(&depot, &["branch", "--list", "lydite/*"]), "");
    assert_eq!(journaux(&racine), Vec::<PathBuf>::new());
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn une_preuve_verte_qui_laisse_un_reste_n_ouvre_rien_sauf_a_une_suite() {
    let (racine, depot, kraken, base) = vise_avec_fichiers("base-reste");
    // Verte, et elle laisse un fichier neuf que git n'ignore pas.
    let laisse = "echo vu> rapport.txt";
    let Err(refus) = ouvrir(&depot, &kraken, &profil(), "v", &base, laisse) else { panic!("un reste est refusé") };
    assert_eq!(refus.code, Code::BaseRouge);
    let attendue = format!(
        "the wave's proof is green on the base {base}, but it leaves changed or new files in its copy: \"rapport.txt\""
    );
    assert_eq!(refus.preuve, attendue);
    for mot in ["Make the proof leave nothing for git to see", ".gitignore", "git add --renormalize .", "`.claude/`"] {
        assert!(refus.correction.contains(mot), "{mot} : {refus}");
    }
    // Un suivi que la preuve récrit en LF et que `git diff` ne montre pas : l'`eol` de .gitattributes.
    let eol = "If git tracks one of these files, without such a mark, and, after the proof, `git diff` shows nothing \
               for it, the proof most likely rewrites it with other line endings: set `eol=lf` or `eol=crlf` for it in \
               .gitattributes, as the proof writes it, and commit.";
    assert!(refus.correction.contains(eol), "{refus}");
    // Ni worktree, ni branche, ni journal : le même retrait qu'une base rouge.
    assert!(!kraken.join("bacs").join("vague-v").exists());
    assert_eq!(git(&depot, &["worktree", "list", "--porcelain"]).matches("worktree ").count(), 1);
    assert_eq!(git(&depot, &["branch", "--list", "lydite/*"]), "");
    assert_eq!(journaux(&racine), Vec::<PathBuf>::new());
    // Avant un découpeur, la même épreuve : le même refus, et son worktree est retiré.
    let Err(refus) = eprouver_la_base(&depot, &kraken, &profil(), &base, laisse) else {
        panic!("un reste est refusé")
    };
    assert_eq!((refus.code, refus.preuve), (Code::BaseRouge, attendue));
    assert_eq!(noms(&kraken.join("bacs")), Vec::<String>::new());
    // Une suite de vague part malgré le reste : elle part d'un travail déjà payé.
    let profil = profil();
    let suite = ouvrir_une_suite(&depot, &kraken, &profil, "v", &base, laisse).unwrap();
    assert!(suite.epreuve().is_some(), "la base s'est éprouvée");
    suite.retirer().unwrap();
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn le_reste_de_la_preuve_nomme_ce_que_git_voit_et_chaque_chemin_sous_un_claude_meme_ignore() {
    let (racine, depot, kraken, base) = vise_avec_fichiers("reste-liste");
    let bac = prise(&depot, &kraken, "t", &base, &[]);
    assert_eq!(reste_de_la_preuve(&profil(), &bac, &base).unwrap(), Vec::<String>::new(), "un bac neuf est propre");
    // Un suivi changé, un neuf ; un neuf que git ignore, qui n'est pas un reste ; un `.claude/` au fond d'un dossier
    // ignoré, et un autre au fond d'un dossier que git voit : `chemins_changes` les taît, chacun se nomme en entier.
    for (chemin, contenu) in [
        ("src/a.txt", "autre\n"),
        ("neuf.txt", "n\n"),
        ("target/x.txt", "x\n"),
        ("target/paquet/.claude/settings.json", "{}"),
        ("doc/.claude/skills/s.md", "s\n"),
    ] {
        ecrire(&bac, chemin, contenu);
    }
    assert_eq!(git(&bac, &["check-ignore", "target/x.txt", "target/paquet/.claude/settings.json"]).lines().count(), 2);
    assert_eq!(
        reste_de_la_preuve(&profil(), &bac, &base).unwrap(),
        ["doc/.claude/skills/s.md", "neuf.txt", "src/a.txt", "target/paquet/.claude/settings.json"]
    );
    assert_eq!(chemins_changes(&bac, &base).unwrap(), ["neuf.txt", "src/a.txt"], "ce que chemins_changes taît");
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn une_butee_du_mur_n_est_pas_un_reste_de_la_preuve_mais_un_fichier_non_vide_ou_inscriptible_l_est() {
    let (racine, depot, kraken, base) = vise_avec_fichiers("reste-butees");
    let profil = profil().avec_proteges(&["secret.env"]);
    let bac = prise(&depot, &kraken, "t", &base, &[]);
    // Une butée à un chemin protégé, à un nom que le mur ferme toujours, et directement sous `.claude/`.
    let butees = ["secret.env", ".bashrc", ".claude/settings.json"];
    for chemin in butees {
        butee(&bac, chemin);
    }
    assert_eq!(reste_de_la_preuve(&profil, &bac, &base).unwrap(), Vec::<String>::new());
    // La même forme, mais qu'on peut écrire : un reste.
    for chemin in butees {
        regler_ecriture(&bac, chemin, true);
    }
    assert_eq!(reste_de_la_preuve(&profil, &bac, &base).unwrap(), [".bashrc", ".claude/settings.json", "secret.env"]);
    // Non vide, elle l'est aussi, même en lecture seule.
    for chemin in butees {
        regler_ecriture(&bac, chemin, true);
        ecrire(&bac, chemin, "écrit\n");
        regler_ecriture(&bac, chemin, false);
    }
    assert_eq!(reste_de_la_preuve(&profil, &bac, &base).unwrap(), [".bashrc", ".claude/settings.json", "secret.env"]);
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn un_git_qui_ne_dit_pas_le_reste_est_6006_et_n_accuse_aucune_main() {
    let (racine, depot, kraken, base) = vise("reste-git");
    let bac = prise(&depot, &kraken, "t", &base, &[]);
    // Une base qui n'est pas un commit : git ne dit pas ce que la preuve a changé depuis elle.
    let refus = reste_de_la_preuve(&profil(), &bac, "pas-un-commit").unwrap_err();
    assert_eq!(refus.code, Code::EntreeSortie, "{refus}");
    let journal = kraken.join("journal.tmp");
    let Err(refus) = eprouver(&profil(), "exit 0", &bac, &journal, "pas-un-commit", Reste::Refuse) else {
        panic!("un git qui ne répond pas ne prouve pas que la base est propre")
    };
    assert_eq!(refus.code, Code::EntreeSortie, "{refus}");
    let debut = "git does not say what the wave's proof leaves in its copy of the base pas-un-commit: ";
    assert!(refus.preuve.starts_with(debut), "{refus}");
    assert!(!refus.correction.contains("hand") && refus.correction.contains("git"), "{refus}");
    // Une suite ne demande rien à git, et la preuve verte passe.
    assert!(eprouver(&profil(), "exit 0", &bac, &journal, "pas-un-commit", Reste::Permis).is_ok());
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn un_geste_rate_avant_la_preuve_est_6006_et_ne_retire_que_le_sien() {
    let (racine, depot, kraken, base) = vise("6006");
    let profil = profil();
    let ouverte = ouvrir(&depot, &kraken, &profil, "v", &base, PREUVE).unwrap();
    // Sa branche existe : la même vague ne se rouvre pas, et rien de la première ne se retire.
    let Err(refus) = ouvrir(&depot, &kraken, &profil, "v", &base, PREUVE) else { panic!("la branche existe") };
    assert_eq!(refus.code, Code::EntreeSortie);
    assert!(refus.preuve.starts_with("git branch lydite/vague-v "), "la commande : {refus}");
    assert!(refus.correction.contains("lydite/vague-v"), "{refus}");
    assert_eq!(git(&depot, &["rev-parse", ouverte.branche()]), base);
    a_sa_tete(&kraken, &base);
    // Son dossier est pris : le worktree ne se pose pas, et la branche que ce geste a posée se retire.
    ecrire(&kraken, "bacs/vague-w/pris.txt", "pris");
    let Err(refus) = ouvrir(&depot, &kraken, &profil, "w", &base, PREUVE) else { panic!("le dossier est pris") };
    assert_eq!(refus.code, Code::EntreeSortie);
    assert!(refus.preuve.starts_with("git worktree add -q --detach "), "la commande : {refus}");
    assert_eq!(git(&depot, &["branch", "--list", "lydite/vague-w"]), "");
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn le_depot_vise_ne_voit_que_des_branches() {
    let (racine, depot, kraken, base) = vise("branches");
    let profil = profil();
    let mut assemblage = ouvrir(&depot, &kraken, &profil, "v", &base, PREUVE).unwrap();
    let verte = prise(&depot, &kraken, "a", &base, &[("a.txt", "a")]);
    assemblage.fusionner(&verte, &base, "a", None, 1, |_, _| Ok(())).1.unwrap();
    let rouge = prise(&depot, &kraken, "r", &base, &[("rouge", "r")]);
    let refus = assemblage.fusionner(&rouge, &base, "r", None, 2, |_, _| Ok(())).1.unwrap_err();
    assert_eq!(refus.code, Code::PreuveRouge);
    // Rien dans le dossier du dépôt visé hors de .git, rien de suivi ni de non suivi ; des branches à Kraken.
    assert_eq!(git(&depot, &["status", "--porcelain", "--untracked-files=all"]), "");
    assert_eq!(noms(&depot), [".git"]);
    let branches = git(&depot, &["for-each-ref", "--format=%(refname)", "refs/heads/lydite"]);
    assert_eq!(
        branches.lines().collect::<Vec<_>>(),
        ["refs/heads/lydite/a", "refs/heads/lydite/r", "refs/heads/lydite/vague-v"]
    );
    // Aucun journal de la preuve ne reste, ni dans le dossier de Kraken, ni ailleurs.
    assert_eq!(noms(&kraken), ["bacs"]);
    assert_eq!(journaux(&racine), Vec::<PathBuf>::new());
    let _ = fs::remove_dir_all(&racine);
}

/// Commite dans le bac tout ce que la main y a changé.
fn commiter(bac: &Path) {
    git(bac, &["add", "-A"]);
    git(bac, &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "commit de la main"]);
}

#[test]
fn les_chemins_changes_disent_le_suivi_le_non_suivi_les_renommes_et_les_commits_mais_pas_l_ignore() {
    let (racine, depot, kraken, base) = vise_avec_fichiers("changes");
    // Un bac que la main n'a pas touché n'a rien de changé.
    let propre = prise(&depot, &kraken, "propre", &base, &[]);
    assert_eq!(chemins_changes(&propre, &base), Ok(Vec::new()));
    // Un modifié, un effacé, un renommé par git (sous ses deux noms), un ajouté à l'index, deux non suivis.
    let bac =
        prise(&depot, &kraken, "t", &base, &[("src/b.txt", "autre\n"), ("ajoute.txt", "1"), ("sous/neuf.txt", "2")]);
    fs::remove_file(bac.join("doc/c.txt")).unwrap();
    git(&bac, &["mv", "src/a.txt", "src/renomme.txt"]);
    git(&bac, &["add", "ajoute.txt"]);
    // Ce que le gel ne prend pas ne compte pas : un fichier ignoré, et l'état de Claude Code ou tout dossier
    // `.claude`, à 7006.
    for ailleurs in ["target/x.o", ".claude/worktrees/x/f", "sous/.Claude/settings.json"] {
        ecrire(&bac, ailleurs, "ailleurs");
    }
    let attendu = ["ajoute.txt", "doc/c.txt", "sous/neuf.txt", "src/a.txt", "src/b.txt", "src/renomme.txt"];
    assert_eq!(chemins_changes(&bac, &base).unwrap(), attendu);
    // Un renommé sans git (un effacé et un non suivi) se dit de même sous ses deux noms.
    let deplace = prise(&depot, &kraken, "deplace", &base, &[]);
    fs::rename(deplace.join("src/b.txt"), deplace.join("src/deplace.txt")).unwrap();
    assert_eq!(chemins_changes(&deplace, &base).unwrap(), ["src/b.txt", "src/deplace.txt"]);
    // Ce que la main a commité compte, bien que `git status` n'en dise plus rien ; puis ce qu'elle change encore.
    let commite = prise(&depot, &kraken, "commite", &base, &[("src/b.txt", "autre\n"), ("commite.txt", "1")]);
    commiter(&commite);
    assert_eq!(git(&commite, &["status", "--porcelain"]), "");
    assert_eq!(chemins_changes(&commite, &base).unwrap(), ["commite.txt", "src/b.txt"]);
    ecrire(&commite, "src/a.txt", "encore\n");
    ecrire(&commite, "src/b.txt", "encore\n");
    assert_eq!(chemins_changes(&commite, &base).unwrap(), ["commite.txt", "src/a.txt", "src/b.txt"]);
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn un_chemin_hors_des_fichiers_est_le_refus_7013() {
    let (racine, depot, kraken, base) = vise_avec_fichiers("hors-fichiers");
    let bac = prise(&depot, &kraken, "t", &base, &[("src/b.txt", "autre\n"), ("src/neuf/x.txt", "1")]);
    // Ce que `fichiers` couvre passe : un chemin, ou un dossier fini par `/` et tout ce qu'il contient, et un chemin
    // de trop qui n'a pas changé n'y fait rien.
    for permis in [&["src/"][..], &["src/b.txt", "src/neuf/"], &["src/b.txt", "src/neuf/x.txt", "doc/c.txt"]] {
        assert_eq!(fichiers_tenus(&bac, &base, "t", &chemins(permis)), Ok(()), "{permis:?}");
    }
    // Ce qu'elle ne couvre pas est le refus 7013, qui cite les chemins de trop puis ceux de `fichiers`, et dit quoi
    // faire.
    let refus = fichiers_tenus(&bac, &base, "t", &chemins(&["src/b.txt"])).unwrap_err();
    assert_eq!(refus.code, Code::HorsFichiers);
    let preuve = r#"the hand of task t changed, outside its files ("src/b.txt"): "src/neuf/x.txt""#;
    assert_eq!(refus.preuve, preuve);
    assert!(refus.correction.contains("Put each of these paths back") && refus.correction.contains("`fichiers`"));
    // La phrase sur la preuve de la main, que rien d'autre ne tient : son début et sa fin.
    let phrase = "If your proof writes one of them because of your change, make it write elsewhere;";
    assert!(refus.correction.contains(phrase), "{refus}");
    assert!(refus.correction.ends_with("do it if that file is yours to change, otherwise say so and stop."), "{refus}");
    // Un dossier sans `/` final n'est que ce nom, qui ne couvre rien dessous ; un dossier n'en couvre pas un autre
    // dont le nom commence de même ; des `fichiers` vides ne couvrent rien.
    for faux in [&["src"][..], &["src/neuf", "src/b.txt"], &["sr/", "src/n/"], &[]] {
        let refus = fichiers_tenus(&bac, &base, "t", &chemins(faux)).unwrap_err();
        assert_eq!(refus.code, Code::HorsFichiers, "{faux:?}");
    }
    // La comparaison est exacte, octet à octet : la casse compte, sous Windows comme ailleurs. Les `fichiers` d'une
    // autre casse que celle de git ne couvrent pas le travail ; un fichier d'une autre casse que les `fichiers`, sur
    // le disque, non plus.
    let les_deux = r#""src/b.txt", "src/neuf/x.txt""#;
    let autres_casses = [(&["SRC/"][..], les_deux), (&["src/B.txt", "src/neuf/"], r#""src/b.txt""#)];
    for (faux, hors) in autres_casses.into_iter().chain([(&["Src/b.txt", "src/Neuf/"][..], les_deux)]) {
        let refus = fichiers_tenus(&bac, &base, "t", &chemins(faux)).unwrap_err();
        assert_eq!(refus.code, Code::HorsFichiers, "{faux:?}");
        assert!(refus.preuve.ends_with(&format!("): {hors}")), "{faux:?} : {refus}");
    }
    let disque = prise(&depot, &kraken, "casse", &base, &[("Dedans.txt", "1")]);
    assert_eq!(fichiers_tenus(&disque, &base, "t", &chemins(&["Dedans.txt"])), Ok(()));
    let refus = fichiers_tenus(&disque, &base, "t", &chemins(&["dedans.txt"])).unwrap_err();
    assert_eq!(refus.preuve, r#"the hand of task t changed, outside its files ("dedans.txt"): "Dedans.txt""#);
    // Un dossier d'une autre casse est un autre dossier là où le disque distingue la casse. Sous Windows, il retombe
    // sur le dossier qui existe, et git rend `src/x.txt`, sous la casse qu'il connaît : `src/` le couvre.
    let dossier = prise(&depot, &kraken, "dossier", &base, &[("SRC/x.txt", "1")]);
    let issue = fichiers_tenus(&dossier, &base, "t", &chemins(&["src/"]));
    if cfg!(windows) {
        assert_eq!(issue, Ok(()));
    } else {
        let refus = issue.unwrap_err();
        assert!(refus.preuve.ends_with(r#": "SRC/x.txt""#), "{refus}");
    }
    // Un renommé, un effacé et un non suivi comptent ; un fichier ignoré, non.
    let travail = prise(&depot, &kraken, "travail", &base, &[("neuf.txt", "1"), ("target/x.o", "ignoré")]);
    fs::remove_file(travail.join("doc/c.txt")).unwrap();
    git(&travail, &["mv", "src/a.txt", "src/renomme.txt"]);
    let refus = fichiers_tenus(&travail, &base, "t", &chemins(&["src/"])).unwrap_err();
    assert!(refus.preuve.ends_with(r#": "doc/c.txt", "neuf.txt""#), "l'effacé et le non suivi : {refus}");
    let tout = chemins(&["src/", "doc/", "neuf.txt"]);
    assert_eq!(fichiers_tenus(&travail, &base, "t", &tout), Ok(()), "ni le renommé de src/, ni l'ignoré");
    let refus = fichiers_tenus(&travail, &base, "t", &chemins(&["doc/", "neuf.txt", "src/renomme.txt"])).unwrap_err();
    assert!(refus.preuve.ends_with(r#": "src/a.txt""#), "le renommé se dit sous son ancien nom : {refus}");
    let refus = fichiers_tenus(&travail, &base, "t", &chemins(&["doc/", "neuf.txt", "src/a.txt"])).unwrap_err();
    assert!(refus.preuve.ends_with(r#": "src/renomme.txt""#), "et sous son nouveau : {refus}");
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn un_chemin_ecrit_apres_la_fin_de_la_tentative_est_refuse_au_gel() {
    let (racine, depot, kraken, base) = vise_avec_fichiers("gel-hors-fichiers");
    let profil = profil();
    let mut assemblage = ouvrir(&depot, &kraken, &profil, "v", &base, PREUVE).unwrap();
    let permis = chemins(&["src/"]);
    // Une première tâche dans ses fichiers passe, et la branche avance : c'est la tête que le refus suivant laisse.
    let couverte = prise(&depot, &kraken, "a", &base, &[("src/b.txt", "autre\n")]);
    let tete = assemblage.fusionner(&couverte, &base, "a", Some(&permis), 1, |_, _| Ok(())).1.unwrap();
    assert_eq!(git(&depot, &["diff", "--name-only", &base, &tete]), "src/b.txt");
    // La main a rendu sa tentative, puis un fichier hors de ses `fichiers` est apparu dans son bac, comme l'écrirait
    // un processus qu'elle a laissé derrière elle : le gel le prend, et le jugement du gel le refuse, sans relance.
    let bac = prise(&depot, &kraken, "t", &base, &[("src/a.txt", "encore\n"), ("hors.txt", "tard")]);
    let (verif, issue) = assemblage
        .fusionner(&bac, &base, "t", Some(&permis), 2, |_, _| panic!("un chemin hors des fichiers ne se note pas"));
    let refus = issue.unwrap_err();
    assert_eq!((refus.code, verif), (Code::HorsFichiers, None));
    assert!(refus.preuve.ends_with(r#": "hors.txt""#), "{refus}");
    assert!(refus.correction.contains("the merge did not happen"), "{refus}");
    assert!(refus.correction.contains("stay at their head"), "{refus}");
    // Le gel a eu lieu, et porte le chemin de trop.
    assert_eq!(git(&bac, &["rev-list", "--count", &format!("{base}..HEAD")]), "1");
    assert_eq!(
        git(&bac, &["show", "--name-only", "--format=", "HEAD"]).lines().collect::<Vec<_>>(),
        ["hors.txt", "src/a.txt"]
    );
    // Ni fusion, ni note : la branche et le worktree de la vague restent à leur tête.
    assert_eq!((assemblage.tete(), git(&depot, &["rev-parse", "lydite/vague-v"])), (tete.as_str(), tete.clone()));
    a_sa_tete(&kraken, &tete);
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn un_refus_7013_cite_vingt_chemins_au_plus() {
    let (racine, depot, kraken, base) = vise_avec_fichiers("beaucoup");
    let bac = prise(&depot, &kraken, "t", &base, &[]);
    for i in 0..25 {
        ecrire(&bac, &format!("lot/f{i:02}.txt"), "1");
    }
    let refus = fichiers_tenus(&bac, &base, "t", &chemins(&["src/"])).unwrap_err();
    let vingt: Vec<String> = (0..20).map(|i| format!("\"lot/f{i:02}.txt\"")).collect();
    assert_eq!(
        refus.preuve,
        format!("the hand of task t changed, outside its files (\"src/\"): {}, and 5 more", vingt.join(", "))
    );
    // Une liste de `fichiers` qui déborde se cite de même, et un chemin avec un caractère de contrôle s'écrit.
    let plus_de_vingt: Vec<String> = (0..21).map(|i| format!("d{i}/")).collect();
    assert!(citer(&plus_de_vingt).ends_with(r#""d19/", and 1 more"#));
    assert_eq!(citer(&chemins(&["a\nb", "\u{1b}[2J", "é.txt"])), r#""a\nb", "\u{1b}[2J", "é.txt""#);
    assert_eq!(citer(&[]), "");
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn git_qui_ne_dit_pas_ce_que_la_main_a_change_est_le_refus_7009() {
    let (racine, depot, kraken, base) = vise_avec_fichiers("liste-ratee");
    let bac = prise(&depot, &kraken, "t", &base, &[("src/b.txt", "autre\n")]);
    // Un bac absent, où git ne part pas, et un départ inconnu, que git refuse : jamais un bac propre, ni un chemin
    // couvert par défaut.
    let refus = fichiers_tenus(&racine.join("absent"), &base, "t", &chemins(&["src/"])).unwrap_err();
    assert_eq!(refus.code, Code::GitImpossible);
    assert!(refus.preuve.starts_with("cannot start git ls-files -v "), "{refus}");
    let refus = fichiers_tenus(&bac, &"0".repeat(40), "t", &chemins(&["src/"])).unwrap_err();
    assert_eq!(refus.code, Code::GitImpossible);
    assert!(refus.preuve.starts_with("git diff --name-only -z --no-renames 0000"), "{refus}");
    assert!(!refus.correction.trim().is_empty());
    // Le même bac, avec un départ connu, passe.
    assert_eq!(fichiers_tenus(&bac, &base, "t", &chemins(&["src/"])), Ok(()));
    let _ = fs::remove_dir_all(&racine);
}

/// Pose une butée du mur : un fichier vide en lecture seule.
fn butee(bac: &Path, chemin: &str) {
    ecrire(bac, chemin, "");
    let fichier = bac.join(chemin);
    let mut droits = fs::metadata(&fichier).unwrap().permissions();
    droits.set_readonly(true);
    fs::set_permissions(&fichier, droits).unwrap();
}

#[test]
fn un_changement_cache_sous_une_marque_de_l_index_est_le_refus_7026_a_chaque_lecture_et_au_gel() {
    let (racine, depot, kraken, base) = vise_avec_fichiers("marques");
    let profil = profil();
    let mut assemblage = ouvrir(&depot, &kraken, &profil, "v", &base, "git status").unwrap();
    for (k, marque) in ["--assume-unchanged", "--skip-worktree"].into_iter().enumerate() {
        let bac = prise(&depot, &kraken, &format!("t{k}"), &base, &[("REMARQUES.lydite", "remarques 2\n")]);
        git(&bac, &["update-index", marque, "src/a.txt"]);
        // Sans changement, la marque ne dit rien.
        assert_eq!(seul_change(&bac, &base, "REMARQUES.lydite", &[], &[]), Ok(()), "{marque}");
        assert_eq!(chemins_changes(&bac, &base).unwrap(), ["REMARQUES.lydite"], "{marque}");
        for efface in [false, true] {
            if efface {
                fs::remove_file(bac.join("src/a.txt")).unwrap();
            } else {
                ecrire(&bac, "src/a.txt", "SECRET\n");
            }
            assert_eq!(git(&bac, &["diff", "--name-only"]), "", "{marque} : git le tait");
            // Lu trois fois, il se dit trois fois : aucune lecture n'ôte la marque pour la suivante.
            for refus in [
                seul_change(&bac, &base, "REMARQUES.lydite", &[], &[]).unwrap_err(),
                chemins_changes(&bac, &base).unwrap_err(),
                assemblage.fusionner(&bac, &base, "t", None, 1, |_, _| panic!("rien ne se fige")).1.unwrap_err(),
            ] {
                assert_eq!(refus.code, Code::ChangementCache, "{marque} : {refus}");
                assert!(refus.preuve.ends_with("`skip-worktree`: \"src/a.txt\""), "{marque} : {refus}");
                assert!(!refus.to_string().contains("SECRET"), "{marque} : {refus}");
            }
            assert_eq!(git(&bac, &["rev-parse", "HEAD"]), base, "{marque} : rien n'est figé");
        }
    }
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn seul_change_laisse_passer_les_vingt_trois_butees_d_un_relecteur_mort() {
    let (racine, depot, kraken, base) = vise("seul-butees");
    let bac = prise(&depot, &kraken, "relecteur", &base, &[("REMARQUES.lydite", "remarques 2\n")]);
    for chemin in BUTEES_DU_RELECTEUR {
        butee(&bac, chemin);
    }
    assert_eq!(seul_change(&bac, &base, "REMARQUES.lydite", &[], &[]), Ok(()));
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn chemins_changes_laisse_passer_les_vingt_trois_butees_d_une_main_de_tache_dont_une_commande_est_morte() {
    let (racine, depot, kraken, base) = vise_avec_fichiers("changes-butees-racine");
    let bac = prise(&depot, &kraken, "t", &base, &[("src/a.txt", "fait\n")]);
    for chemin in BUTEES_DU_RELECTEUR {
        butee(&bac, chemin);
    }
    // Sans chemin protégé, puis avec ceux d'un profil : les butées de la racine ne comptent ni d'un côté ni de l'autre.
    assert_eq!(super::chemins_changes(&bac, &base, &[]).unwrap(), ["src/a.txt"]);
    let profil = profil().avec_proteges(&["vendor/"]);
    assert_eq!(super::chemins_changes(&bac, &base, profil.proteges()).unwrap(), ["src/a.txt"]);
    // Une de ces butées ajoutée à l'index compte : le contrôle ci-dessus peut échouer.
    git(&bac, &["add", "-f", ".bashrc"]);
    assert_eq!(super::chemins_changes(&bac, &base, &[]).unwrap(), [".bashrc", "src/a.txt"]);
    assert_eq!(super::chemins_changes(&bac, &base, profil.proteges()).unwrap(), [".bashrc", "src/a.txt"]);
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn seul_change_refuse_en_7014_un_nom_de_butee_qui_n_en_est_pas_une() {
    // Un `.bashrc` non vide, vide mais qu'on peut écrire, présent au départ, suivi (ajouté à l'index), un dossier :
    // chacun reste le refus 7014, qui le cite ; un nom hors des listes, de même. Le lien a son test, sous Unix.
    let (racine, depot, kraken, _) = vise("seul-pas-butees");
    ecrire(&depot, ".gitconfig", "");
    git(&depot, &["add", "-A"]);
    git(&depot, &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "gitconfig"]);
    let base = git(&depot, &["rev-parse", "HEAD"]);
    /// Ce que la main fait dans son bac.
    type Pose = fn(&Path);
    let cas: [(&str, Pose); 7] = [
        ("non-vide", |bac| {
            butee(bac, ".bashrc");
            regler_ecriture(bac, ".bashrc", true);
            fs::write(bac.join(".bashrc"), "x").unwrap();
            regler_ecriture(bac, ".bashrc", false);
        }),
        ("inscriptible", |bac| ecrire(bac, ".bashrc", "")),
        ("present-au-depart", |bac| {
            // Le fichier suivi du départ quitte l'index, puis une butée le remplace : il n'est pas absent du départ.
            git(bac, &["rm", "-q", "--cached", ".gitconfig"]);
            fs::remove_file(bac.join(".gitconfig")).unwrap();
            butee(bac, ".gitconfig");
        }),
        ("suivi", |bac| {
            butee(bac, ".bashrc");
            git(bac, &["add", "-f", ".bashrc"]);
        }),
        ("dossier", |bac| ecrire(bac, ".bashrc/x", "")),
        ("hors-des-listes", |bac| butee(bac, ".autrerc")),
        ("claude-inscriptible", |bac| ecrire(bac, ".claude/loop.md", "")),
    ];
    let cite = [".bashrc", ".bashrc", ".gitconfig", ".bashrc", ".bashrc/x", ".autrerc", ".claude/loop.md"];
    for ((nom, pose), cite) in cas.into_iter().zip(cite) {
        let bac = prise(&depot, &kraken, nom, &base, &[("REMARQUES.lydite", "remarques 2\n")]);
        pose(&bac);
        let refus = seul_change(&bac, &base, "REMARQUES.lydite", &[], &[]).unwrap_err();
        assert_eq!(refus.code, Code::BacTouche, "{nom}: {refus}");
        assert!(refus.preuve.contains(&format!("{cite:?}")), "{nom}: {refus}");
    }
    let _ = fs::remove_dir_all(&racine);
}

#[cfg(unix)]
#[test]
fn seul_change_refuse_en_7014_un_bashrc_qui_est_un_lien_vers_un_fichier_vide_en_lecture_seule() {
    let (racine, depot, kraken, base) = vise("seul-lien-butee");
    let bac = prise(&depot, &kraken, "relecteur", &base, &[("REMARQUES.lydite", "remarques 2\n")]);
    // La cible a la forme d'une butée, mais elle est hors du bac, sous le dossier temporaire du test.
    butee(&racine, "cible-vide");
    std::os::unix::fs::symlink(racine.join("cible-vide"), bac.join(".bashrc")).unwrap();
    let refus = seul_change(&bac, &base, "REMARQUES.lydite", &[], &[]).unwrap_err();
    assert_eq!(refus.code, Code::BacTouche, "{refus}");
    assert!(refus.preuve.contains(r#"".bashrc""#), "{refus}");
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn seul_change_laisse_passer_une_butee_a_un_chemin_protege_absent_du_depart_mais_pas_celle_de_l_index() {
    // Un dépôt sans `.agents/` : la butée du chemin protégé d'office (les leçons) est posée dans un dossier que le
    // bac à sable crée pour elle.
    let (racine, depot, kraken, base) = vise("seul-butee-protegee");
    assert!(!depot.join(".agents").exists());
    let profil = profil();
    let bac = prise(&depot, &kraken, "relecteur", &base, &[("REMARQUES.lydite", "remarques 2\n")]);
    butee(&bac, ".agents/skills");
    // Sans les chemins protégés du profil, la butée est un changement : le contrôle peut échouer.
    let refus = seul_change(&bac, &base, "REMARQUES.lydite", &[], &[]).unwrap_err();
    assert_eq!(refus.code, Code::BacTouche, "{refus}");
    assert!(refus.preuve.contains(r#"".agents/skills""#), "{refus}");
    assert_eq!(seul_change(&bac, &base, "REMARQUES.lydite", &[], profil.proteges()), Ok(()));
    // Ajoutée à l'index, elle compte : le refus 7014, qui la cite.
    git(&bac, &["add", "-f", ".agents/skills"]);
    let refus = seul_change(&bac, &base, "REMARQUES.lydite", &[], profil.proteges()).unwrap_err();
    assert_eq!(refus.code, Code::BacTouche, "{refus}");
    assert!(refus.preuve.contains(r#"".agents/skills""#), "{refus}");
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn un_nom_de_butee_sous_la_racine_n_est_pas_une_butee() {
    // Avec une vraie butée `.bashrc` à la racine, un `src/.bashrc` non suivi, vide et en lecture seule reste un
    // changement.
    let (racine, depot, kraken, base) = vise_avec_fichiers("butee-sous-la-racine");
    let bac = prise(&depot, &kraken, "relecteur", &base, &[("REMARQUES.lydite", "remarques 2\n")]);
    butee(&bac, ".bashrc");
    butee(&bac, "src/.bashrc");
    let refus = seul_change(&bac, &base, "REMARQUES.lydite", &[], &[]).unwrap_err();
    assert_eq!(refus.code, Code::BacTouche, "{refus}");
    assert!(refus.preuve.contains(r#"besides REMARQUES.lydite: "src/.bashrc""#), "{refus}");
    // La main d'une tâche : le vrai changement et `src/.bashrc`, sans la butée de la racine.
    let bac = prise(&depot, &kraken, "t", &base, &[("src/a.txt", "fait\n")]);
    butee(&bac, ".bashrc");
    butee(&bac, "src/.bashrc");
    assert_eq!(super::chemins_changes(&bac, &base, &[]).unwrap(), ["src/.bashrc", "src/a.txt"]);
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn chemins_changes_rend_un_bashrc_qui_est_un_lien_vers_un_fichier_vide_en_lecture_seule() {
    let (racine, depot, kraken, base) = vise_avec_fichiers("changes-lien-butee");
    let bac = prise(&depot, &kraken, "t", &base, &[("src/a.txt", "fait\n")]);
    // La cible a la forme d'une butée, mais elle est hors du bac, sous le dossier temporaire du test.
    butee(&racine, "cible-vide");
    if lier(&racine.join("cible-vide"), &bac.join(".bashrc")) {
        assert_eq!(super::chemins_changes(&bac, &base, &[]).unwrap(), [".bashrc", "src/a.txt"]);
    }
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn le_gel_epargne_les_butees_du_mur() {
    let (racine, depot, kraken, base) = vise("gel-butees");
    let profil = profil();
    let mut assemblage = ouvrir(&depot, &kraken, &profil, "v", &base, PREUVE).unwrap();
    let bac = prise(&depot, &kraken, "t", &base, &[("travail.txt", "fait")]);
    for nom in ["settings.json", "settings.local.json", "skills", "loop.md"] {
        butee(&bac, &format!(".claude/{nom}"));
    }
    assert_eq!(sans_claude(&bac, &base), Ok(()));
    let (_, issue) = assemblage.fusionner(&bac, &base, "t", None, 1, |_, _| Ok(()));
    issue.unwrap();
    // Le commit du gel ne porte que le vrai changement.
    assert_eq!(git(&bac, &["diff", "--name-only", &base, "HEAD"]), "travail.txt");
    assert_ne!(assemblage.tete(), base.as_str());
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn le_gel_ne_nomme_pas_une_butee_que_git_ignore() {
    let (racine, depot, kraken, base) = vise("gel-butee-ignoree");
    // Claude Code écrit ce motif dans l'exclusion globale de git ; git refuse qu'une exclusion nomme un fichier ignoré.
    fs::create_dir_all(depot.join(".git/info")).unwrap();
    fs::write(depot.join(".git/info/exclude"), "**/.claude/settings.local.json\n").unwrap();
    let profil = profil();
    let mut assemblage = ouvrir(&depot, &kraken, &profil, "v", &base, PREUVE).unwrap();
    let bac = prise(&depot, &kraken, "t", &base, &[("travail.txt", "fait")]);
    for nom in ["settings.json", "settings.local.json"] {
        butee(&bac, &format!(".claude/{nom}"));
    }
    assert_eq!(sans_claude(&bac, &base), Ok(()));
    let (_, issue) = assemblage.fusionner(&bac, &base, "t", None, 1, |_, _| Ok(()));
    issue.unwrap();
    assert_eq!(git(&bac, &["diff", "--name-only", &base, "HEAD"]), "travail.txt");
    assert!(bac.join(".claude/settings.local.json").is_file());
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn le_gel_ne_commite_pas_une_butee_de_la_racine_et_ne_la_prend_pas_pour_un_7021() {
    let (racine, depot, kraken, base) = vise("gel-butees-racine");
    let profil = profil();
    let mut assemblage = ouvrir(&depot, &kraken, &profil, "v", &base, PREUVE).unwrap();
    // Sans `fichiers`, puis avec ceux de la tâche : le gel est jugé de même, et la butée n'y entre pas.
    let permis = chemins(&["b.txt"]);
    for (k, id, fichier, fichiers) in [(1, "a", "a.txt", None), (2, "b", "b.txt", Some(permis.as_slice()))] {
        let bac = prise(&depot, &kraken, id, &base, &[(fichier, id)]);
        for chemin in BUTEES_DU_RELECTEUR {
            butee(&bac, chemin);
        }
        let (_, issue) = assemblage.fusionner(&bac, &base, id, fichiers, k, |_, _| Ok(()));
        let sha = issue.unwrap_or_else(|refus| panic!("{id} : {refus}"));
        assert_eq!(assemblage.tete(), sha.as_str(), "{id}");
        // Le commit du gel ne porte que le vrai changement : aucune des butées de la racine n'y est.
        assert_eq!(git(&bac, &["diff", "--name-only", &base, "HEAD"]), fichier, "{id}");
        // Le même diff voit une butée dès qu'elle est à l'index : le contrôle ci-dessus peut échouer.
        git(&bac, &["add", "-f", ".bashrc"]);
        assert_eq!(git(&bac, &["diff", "--cached", "--name-only"]), ".bashrc", "{id}");
    }
    assert_eq!(fichiers(&depot, "lydite/vague-v"), ["a.txt", "b.txt"]);
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn le_gel_refuse_un_fichier_non_vide_ou_inscriptible_sous_claude() {
    for (nom, contenu, lecture_seule) in [("non-vide", "x", true), ("inscriptible", "", false)] {
        let (racine, depot, kraken, base) = vise(&format!("gel-pas-butee-{nom}"));
        let profil = profil();
        let assemblage = ouvrir(&depot, &kraken, &profil, "v", &base, PREUVE).unwrap();
        let bac = prise(&depot, &kraken, "t", &base, &[("travail.txt", "fait")]);
        butee(&bac, ".claude/loop.md");
        assert_eq!(sans_claude(&bac, &base), Ok(()));
        let fichier = bac.join(".claude/loop.md");
        let mut droits = fs::metadata(&fichier).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        droits.set_readonly(false);
        fs::set_permissions(&fichier, droits.clone()).unwrap();
        fs::write(&fichier, contenu).unwrap();
        droits.set_readonly(lecture_seule);
        fs::set_permissions(&fichier, droits).unwrap();
        let (Jouees { verif, .. }, issue) = assemblage.assembler(
            &bac,
            &base,
            "t",
            None,
            1,
            &[],
            &[],
            |_| Ok(()),
            |_, _| Ok(()),
            |_, _| panic!("un .claude au gel ne se note pas"),
        );
        let refus = issue.unwrap_err();
        assert_eq!((refus.code, verif), (Code::ClaudeTouche, None), "{nom}");
        assert!(refus.preuve.ends_with(r#": ".claude/loop.md""#), "{refus}");
        let _ = fs::remove_dir_all(&racine);
    }
}

/// Rend le fichier `chemin` du bac inscriptible ou en lecture seule.
fn regler_ecriture(bac: &Path, chemin: &str, inscriptible: bool) {
    let fichier = bac.join(chemin);
    let mut droits = fs::metadata(&fichier).unwrap().permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    droits.set_readonly(!inscriptible);
    fs::set_permissions(&fichier, droits).unwrap();
}

#[test]
fn une_butee_a_un_chemin_protege_absent_n_est_ni_7013_ni_7018_et_le_gel_ne_la_commite_pas() {
    let cas = [
        ("lecons", profil(), ".agents/skills"),
        ("dossier", profil().avec_proteges(&["vendor/"]), "vendor"),
        ("fichier", profil().avec_proteges(&["secret.env"]), "secret.env"),
    ];
    for (nom, profil, chemin) in cas {
        let (racine, depot, kraken, base) = vise_avec_fichiers(&format!("butee-protegee-{nom}"));
        let proteges = profil.proteges();
        let permis = chemins(&["src/"]);
        let bac = prise(&depot, &kraken, "t", &base, &[("src/a.txt", "fait\n")]);
        butee(&bac, chemin);
        // Git voit la butée, comme un non suivi : sans la tolérance, elle serait un chemin changé.
        let vu = git(&bac, &["status", "--porcelain", "--untracked-files=all"]);
        assert!(vu.lines().any(|ligne| ligne == format!("?? {chemin}")), "{nom} : {vu}");
        let mut avec = vec!["src/a.txt".to_string(), chemin.to_string()];
        avec.sort();
        assert_eq!(super::chemins_changes(&bac, &base, &[]).unwrap(), avec, "{nom}");
        let refus = super::fichiers_tenus(&bac, &base, "t", &permis, &[]).unwrap_err();
        assert_eq!(refus.code, Code::HorsFichiers, "{nom}");
        // Avec les chemins protégés du profil : ni 7018, ni 7013, ni chemin changé.
        assert_eq!(proteges_tenus(&bac, &base, "t", proteges), Ok(()), "{nom}");
        assert_eq!(super::fichiers_tenus(&bac, &base, "t", &permis, proteges), Ok(()), "{nom}");
        assert_eq!(super::chemins_changes(&bac, &base, proteges).unwrap(), ["src/a.txt"], "{nom}");
        // Le gel ne la commite pas : la branche de la vague reçoit le vrai changement, et lui seul.
        let mut assemblage = ouvrir(&depot, &kraken, &profil, "v", &base, PREUVE).unwrap();
        let sha = assemblage.fusionner(&bac, &base, "t", Some(&permis), 1, |_, _| Ok(())).1.unwrap();
        assert_eq!(git(&bac, &["diff", "--name-only", &base, "HEAD"]), "src/a.txt", "{nom}");
        assert!(!fichiers(&depot, &sha).iter().any(|fichier| fichier.starts_with(chemin)), "{nom}");
        let _ = fs::remove_dir_all(&racine);
    }
}

#[test]
fn un_fichier_non_vide_ou_inscriptible_a_un_chemin_protege_reste_le_refus_7018() {
    for (nom, contenu, lecture_seule) in [("non-vide", "x", true), ("inscriptible", "", false)] {
        let (racine, depot, kraken, base) = vise_avec_fichiers(&format!("protege-pas-butee-{nom}"));
        let profil = profil();
        let permis = chemins(&["src/"]);
        let bac = prise(&depot, &kraken, "t", &base, &[("src/a.txt", "fait\n"), (".agents/skills", contenu)]);
        regler_ecriture(&bac, ".agents/skills", !lecture_seule);
        // À la fin de la tentative, avant les `fichiers`.
        let refus = proteges_tenus(&bac, &base, "t", profil.proteges()).unwrap_err();
        assert_eq!(refus.code, Code::CheminProtege, "{nom}");
        assert!(refus.preuve.ends_with(r#": ".agents/skills""#), "{nom} : {refus}");
        // Au gel : la tâche est refusée, rien n'est noté.
        let assemblage = ouvrir(&depot, &kraken, &profil, "v", &base, PREUVE).unwrap();
        let (Jouees { verif, .. }, issue) = assemblage.assembler(
            &bac,
            &base,
            "t",
            Some(&permis),
            1,
            &[],
            &[],
            |_| Ok(()),
            |_, _| Ok(()),
            |_, _| panic!("un chemin protégé ne se note pas"),
        );
        let refus = issue.unwrap_err();
        assert_eq!((refus.code, verif), (Code::CheminProtege, None), "{nom}");
        assert!(refus.preuve.ends_with(r#": ".agents/skills""#), "{nom} : {refus}");
        let _ = fs::remove_dir_all(&racine);
    }
}

#[test]
fn un_fichier_vide_en_lecture_seule_a_un_nom_hors_des_listes_reste_un_chemin_change() {
    let (racine, depot, kraken, base) = vise_avec_fichiers("butee-non-protegee");
    let profil = profil();
    let permis = chemins(&["src/"]);
    let bac = prise(&depot, &kraken, "t", &base, &[("src/a.txt", "fait\n")]);
    butee(&bac, ".autrerc");
    let attendu = [".autrerc", "src/a.txt"];
    assert_eq!(super::chemins_changes(&bac, &base, profil.proteges()).unwrap(), attendu);
    // Il n'est pas protégé : pas de 7018 ; mais il n'est pas dans les `fichiers` de la tâche : 7013.
    assert_eq!(proteges_tenus(&bac, &base, "t", profil.proteges()), Ok(()));
    let refus = super::fichiers_tenus(&bac, &base, "t", &permis, profil.proteges()).unwrap_err();
    assert_eq!(refus.code, Code::HorsFichiers);
    assert!(refus.preuve.ends_with(r#": ".autrerc""#), "{refus}");
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn un_chemin_protege_qui_existait_au_depart_et_que_la_main_change_reste_le_refus_7018() {
    let (racine, depot, kraken, _) = vise("protege-present");
    ecrire(&depot, "secret.env", "x");
    git(&depot, &["add", "-A"]);
    git(&depot, &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "secret"]);
    let base = git(&depot, &["rev-parse", "HEAD"]);
    let profil = profil().avec_proteges(&["secret.env"]);
    // La main le vide et lui ôte l'écriture : il a la forme d'une butée, mais il existait au départ.
    let bac = prise(&depot, &kraken, "t", &base, &[("secret.env", "")]);
    regler_ecriture(&bac, "secret.env", false);
    let refus = proteges_tenus(&bac, &base, "t", profil.proteges()).unwrap_err();
    assert_eq!(refus.code, Code::CheminProtege);
    assert!(refus.preuve.ends_with(r#": "secret.env""#), "{refus}");
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn un_chemin_protege_change_est_le_refus_7018_a_la_fin_de_la_tentative() {
    let (racine, depot, kraken, base) = vise_avec_fichiers("protege-tentative");
    let bac = prise(&depot, &kraken, "t", &base, &[("src/b.txt", "autre\n"), ("src/neuf/x.txt", "1")]);
    // Sans chemin du profil, ces fichiers sont libres ; git est interrogé quand même, pour ce qui est protégé d'office.
    assert_eq!(proteges_tenus(&bac, &base, "t", &[]), Ok(()));
    let refus = proteges_tenus(&racine.join("absent"), &"0".repeat(40), "t", &[]).unwrap_err();
    assert_eq!(refus.code, Code::GitImpossible);
    // Un fichier protégé change : le refus 7018, avec la preuve et la correction de la tentative.
    let refus = proteges_tenus(&bac, &base, "t", &chemins(&["src/b.txt"])).unwrap_err();
    assert_eq!(refus.code, Code::CheminProtege);
    let preuve = r#"the hand of task t changed protected paths: "src/b.txt""#;
    assert_eq!(refus.preuve, preuve);
    assert!(refus.correction.contains("only the human opens a path of `proteges`, in the profile"), "{refus}");
    // Un dossier protégé couvre ce qui est sous lui, jusqu'au non suivi, et rien de ses voisins de même préfixe.
    let refus = proteges_tenus(&bac, &base, "t", &chemins(&["src/"])).unwrap_err();
    assert_eq!(refus.code, Code::CheminProtege);
    assert!(refus.preuve.ends_with(r#": "src/b.txt", "src/neuf/x.txt""#), "{refus}");
    assert_eq!(proteges_tenus(&bac, &base, "t", &chemins(&["sr/", "src/neuf", "doc/", "src/a.txt"])), Ok(()));
    // Un chemin protégé effacé est changé ; commité, de même.
    let efface = prise(&depot, &kraken, "efface", &base, &[]);
    fs::remove_file(efface.join("doc/c.txt")).unwrap();
    let refus = proteges_tenus(&efface, &base, "t", &chemins(&["doc/c.txt"])).unwrap_err();
    assert!(refus.preuve.ends_with(r#": "doc/c.txt""#), "{refus}");
    let commite = prise(&depot, &kraken, "commite", &base, &[("src/a.txt", "commité\n")]);
    commiter(&commite);
    let refus = proteges_tenus(&commite, &base, "t", &chemins(&["src/a.txt"])).unwrap_err();
    assert_eq!(refus.code, Code::CheminProtege);
    // Un git qui ne répond pas est le refus 7009, pas un « rien changé ».
    let refus = proteges_tenus(&racine.join("absent"), &base, "t", &chemins(&["src/"])).unwrap_err();
    assert_eq!(refus.code, Code::GitImpossible);
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn les_lecons_sont_protegees_meme_pour_un_profil_sans_proteges() {
    let (racine, depot, kraken, base) = vise_avec_fichiers("protege-lecons");
    let profil = profil();
    assert_eq!(profil.proteges(), [".agents/skills/"]);
    // À la fin de la tentative : une leçon changée est le refus 7018 ; un fichier voisin est libre.
    let lecon = prise(&depot, &kraken, "lecon", &base, &[(".agents/skills/x/SKILL.md", "pas une lecon\n")]);
    let refus = proteges_tenus(&lecon, &base, "t", profil.proteges()).unwrap_err();
    assert_eq!(refus.code, Code::CheminProtege);
    assert!(refus.preuve.ends_with(r#": ".agents/skills/x/SKILL.md""#), "{refus}");
    let voisin = prise(&depot, &kraken, "voisin", &base, &[(".agents/autre", "libre\n"), (".agents/skillset/y", "1")]);
    assert_eq!(proteges_tenus(&voisin, &base, "t", profil.proteges()), Ok(()));
    // Au gel : la tâche est refusée, rien n'est fusionné ; le voisin s'assemble.
    let mut assemblage = ouvrir(&depot, &kraken, &profil, "v", &base, PREUVE).unwrap();
    let (Jouees { verif, .. }, issue) = assemblage.assembler(
        &lecon,
        &base,
        "lecon",
        None,
        1,
        &[],
        &[],
        |_| Ok(()),
        |_, _| Ok(()),
        |_, _| panic!("une leçon changée ne se note pas"),
    );
    assert_eq!((issue.unwrap_err().code, verif), (Code::CheminProtege, None));
    assert_eq!(assemblage.tete(), base);
    let sha = assemblage.fusionner(&voisin, &base, "voisin", None, 2, |_, _| Ok(())).1.unwrap();
    assert!(fichiers(&depot, &sha).contains(&".agents/autre".to_string()));
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn un_chemin_protege_au_gel_refuse_la_tache_et_rien_n_est_fusionne() {
    let (racine, depot, kraken, base) = vise_avec_fichiers("protege-gel");
    let profil = Profil::faux(vec!["lydite-main-inutile".into()], DELAI).avec_proteges(&["src/b.txt", "doc/"]);
    let mut assemblage = ouvrir(&depot, &kraken, &profil, "v", &base, PREUVE).unwrap();
    let a_la_tete = |assemblage: &Assemblage<'_>| {
        assert_eq!((assemblage.tete(), git(&depot, &["rev-parse", "lydite/vague-v"])), (base.as_str(), base.clone()));
        a_sa_tete(&kraken, &base);
    };
    // Des `fichiers` qui couvrent le chemin protégé ne le sauvent pas : le protégé l'emporte.
    let couvrant = prise(&depot, &kraken, "a", &base, &[("src/a.txt", "ok\n"), ("src/b.txt", "autre\n")]);
    let permis = chemins(&["src/"]);
    let (Jouees { verif, .. }, issue) = assemblage.assembler(
        &couvrant,
        &base,
        "a",
        Some(&permis),
        1,
        &[],
        &[],
        |_| Ok(()),
        |_, _| Ok(()),
        |_, _| panic!("un chemin protégé ne se note pas"),
    );
    let refus = issue.unwrap_err();
    assert_eq!((refus.code, verif), (Code::CheminProtege, None));
    assert_eq!(refus.preuve, r#"the hand of task a changed protected paths: "src/b.txt""#);
    assert!(refus.correction.starts_with("The task is refused and nothing of it is merged. Restore these paths"));
    assert!(refus.correction.contains("only the human opens a path of `proteges`, in the profile"));
    a_la_tete(&assemblage);
    // Une tâche sans `fichiers` reste bornée par `proteges`, et un dossier protégé couvre ce qui est sous lui.
    let libre = prise(&depot, &kraken, "b", &base, &[("neuf.txt", "1"), ("doc/profond/d.txt", "2")]);
    let (Jouees { verif, .. }, issue) = assemblage.assembler(
        &libre,
        &base,
        "b",
        None,
        2,
        &[],
        &[],
        |_| Ok(()),
        |_, _| Ok(()),
        |_, _| panic!("un chemin protégé ne se note pas"),
    );
    let refus = issue.unwrap_err();
    assert_eq!((refus.code, verif), (Code::CheminProtege, None));
    assert!(refus.preuve.ends_with(r#": "doc/profond/d.txt""#), "{refus}");
    a_la_tete(&assemblage);
    // Par `fusionner`, la tête et la branche reviennent de même, et la tâche refusée ne laisse rien derrière.
    let (_, issue) = assemblage.fusionner(&libre, &base, "b", None, 2, |_, _| panic!("rien ne se note"));
    assert_eq!(issue.unwrap_err().code, Code::CheminProtege);
    a_la_tete(&assemblage);
    // Un travail qui ne touche aucun chemin protégé s'assemble comme avant, avec ou sans `fichiers`.
    let bon = prise(&depot, &kraken, "c", &base, &[("src/a.txt", "bon\n")]);
    let sha = assemblage.fusionner(&bon, &base, "c", Some(&permis), 3, |_, _| Ok(())).1.unwrap();
    assert_eq!(assemblage.tete(), sha);
    let propre = prise(&depot, &kraken, "d", &sha, &[("neuf2.txt", "2")]);
    assert!(assemblage.fusionner(&propre, &sha, "d", None, 4, |_, _| Ok(())).1.is_ok());
    let _ = fs::remove_dir_all(&racine);
}

/// Le SHA-256 de ces octets, en hexadécimaux.
fn sha(octets: &str) -> String {
    hex(&sha256(octets.as_bytes()))
}

/// Comme [`vise`], mais la base dit `* text=auto` : git y normalise les fins de ligne `\r\n` en `\n` à l'ajout, et le
/// commit gelé garde d'autres octets que le disque.
fn vise_normalisant(nom: &str) -> (PathBuf, PathBuf, PathBuf, String) {
    let (racine, depot, kraken, _) = vise(nom);
    ecrire(&depot, ".gitattributes", "* text=auto\n");
    git(&depot, &["add", "-A"]);
    git(&depot, &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "normalise"]);
    let base = git(&depot, &["rev-parse", "HEAD"]);
    (racine, depot, kraken, base)
}

/// Le gel de la tâche `id` (numéro `k`) sous ces épingles, sans note de fusion ni d'empreintes à attendre : le refus,
/// ou le sha de la fusion et ce que la note des empreintes a reçu.
fn geler_sous_epingles(
    assemblage: &mut Assemblage<'_>,
    bac: &Path,
    base: &str,
    (id, fichiers, k): (&str, Option<&[String]>, usize),
    epingles: &[Epingle<'_>],
) -> Result<(String, Vec<String>), Refus> {
    let mut notees = Vec::new();
    let (_, issue) = assemblage.fusionner_et_noter_le_gel(
        bac,
        base,
        id,
        fichiers,
        k,
        epingles,
        &[],
        |_| Ok(()),
        |_, lues| {
            notees = lues;
            Ok(())
        },
        |_, _| Ok(()),
    );
    issue.map(|sha| (sha, notees))
}

#[test]
fn un_fichier_epingle_que_git_garde_sous_d_autres_octets_que_le_disque_est_le_refus_7022_au_gel() {
    let (racine, depot, kraken, base) = vise_normalisant("empreinte-normalisee");
    let profil = profil();
    let mut assemblage = ouvrir(&depot, &kraken, &profil, "v", &base, PREUVE).unwrap();
    let (disque, garde) = (sha("a\r\nb\r\n"), sha("a\nb\n"));
    assert_ne!(disque, garde);
    let permis = chemins(&["src/"]);
    // Épinglé par l'empreinte des octets du disque (`\r\n`) : git garde `\n`, le gel refuse, la branche ne bouge pas.
    let bac = prise(&depot, &kraken, "a", &base, &[("src/crlf.txt", "a\r\nb\r\n")]);
    let pins = [Epingle { tache: "a", fichier: "src/crlf.txt", empreinte: &disque }];
    let refus = geler_sous_epingles(&mut assemblage, &bac, &base, ("a", Some(&permis), 1), &pins).unwrap_err();
    assert_eq!(refus.code.numero(), 7022, "{refus}");
    for vu in ["task a", "src/crlf.txt", disque.as_str(), garde.as_str()] {
        assert!(refus.preuve.contains(vu), "{vu} : {refus}");
    }
    assert!(refus.correction.contains("fresh wave") && refus.correction.contains("bytes git stores"), "{refus}");
    assert_eq!((assemblage.tete(), git(&depot, &["rev-parse", "lydite/vague-v"])), (base.as_str(), base.clone()));
    a_sa_tete(&kraken, &base);
    // Épinglé par l'empreinte de ce que git garde : la tâche est assemblée, et la note dit son épingle.
    let bac = prise(&depot, &kraken, "b", &base, &[("src/crlf.txt", "a\r\nb\r\n")]);
    let pins = [Epingle { tache: "b", fichier: "src/crlf.txt", empreinte: &garde }];
    let (sha_fusion, notees) =
        geler_sous_epingles(&mut assemblage, &bac, &base, ("b", Some(&permis), 2), &pins).unwrap();
    assert_eq!(notees, [format!("src/crlf.txt {garde}")]);
    assert_eq!(assemblage.tete(), sha_fusion);
    assert_eq!(git(&depot, &["show", &format!("{sha_fusion}:src/crlf.txt")]), "a\nb");
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn une_tache_sans_fichiers_qui_a_une_epingle_est_controlee_au_gel() {
    let (racine, depot, kraken, base) = vise("empreinte-sans-fichiers");
    let profil = profil();
    let mut assemblage = ouvrir(&depot, &kraken, &profil, "v", &base, PREUVE).unwrap();
    let attendue = sha("x\n");
    let pins_de = |id| [Epingle { tache: id, fichier: "x.txt", empreinte: &attendue }];
    // Le fichier épinglé manque : la tâche n'a ni `fichiers` ni chemin protégé, et le gel la refuse en 7022.
    let bac = prise(&depot, &kraken, "t", &base, &[("autre.txt", "y\n")]);
    let refus = geler_sous_epingles(&mut assemblage, &bac, &base, ("t", None, 1), &pins_de("t")).unwrap_err();
    assert_eq!(refus.code.numero(), 7022, "{refus}");
    assert!(refus.preuve.contains("x.txt") && refus.preuve.contains(&attendue), "{refus}");
    assert!(refus.preuve.contains("git stores no such file"), "{refus}");
    assert_eq!((assemblage.tete(), git(&depot, &["rev-parse", "lydite/vague-v"])), (base.as_str(), base.clone()));
    // Un autre octet : refusé de même, la preuve cite l'empreinte vue.
    let bac = prise(&depot, &kraken, "u", &base, &[("x.txt", "z\n")]);
    let refus = geler_sous_epingles(&mut assemblage, &bac, &base, ("u", None, 2), &pins_de("u")).unwrap_err();
    assert_eq!(refus.code.numero(), 7022, "{refus}");
    assert!(refus.preuve.contains(&sha("z\n")), "{refus}");
    // Le bon octet : assemblé.
    let bac = prise(&depot, &kraken, "v", &base, &[("x.txt", "x\n")]);
    let (_, notees) = geler_sous_epingles(&mut assemblage, &bac, &base, ("v", None, 3), &pins_de("v")).unwrap();
    assert_eq!(notees, [format!("x.txt {attendue}")]);
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn un_gel_qui_change_le_fichier_epingle_d_une_autre_tache_est_refuse_en_7022() {
    let (racine, depot, kraken, base) = vise_avec_fichiers("empreinte-d-une-autre");
    let profil = profil();
    let mut assemblage = ouvrir(&depot, &kraken, &profil, "v", &base, PREUVE).unwrap();
    // `autre` épingle `src/a.txt`, que la base porte déjà sous cette empreinte.
    let attendue = sha("a\n");
    let pins = [Epingle { tache: "autre", fichier: "src/a.txt", empreinte: &attendue }];
    let permis = chemins(&["src/"]);
    // Une tâche qui change ce fichier est refusée, bien qu'il soit dans ses `fichiers` ; la preuve nomme les deux.
    let bac = prise(&depot, &kraken, "t", &base, &[("src/a.txt", "changé\n")]);
    let refus = geler_sous_epingles(&mut assemblage, &bac, &base, ("t", Some(&permis), 1), &pins).unwrap_err();
    assert_eq!(refus.code.numero(), 7022, "{refus}");
    for vu in ["task t", "task autre", "src/a.txt", attendue.as_str(), sha("changé\n").as_str()] {
        assert!(refus.preuve.contains(vu), "{vu} : {refus}");
    }
    assert_eq!((assemblage.tete(), git(&depot, &["rev-parse", "lydite/vague-v"])), (base.as_str(), base.clone()));
    // Sans `fichiers` non plus, rien ne passe.
    let bac = prise(&depot, &kraken, "u", &base, &[("src/a.txt", "encore\n")]);
    let refus = geler_sous_epingles(&mut assemblage, &bac, &base, ("u", None, 2), &pins).unwrap_err();
    assert_eq!(refus.code.numero(), 7022, "{refus}");
    // Une tâche qui ne touche pas ce fichier n'a rien à voir avec l'épingle d'une autre : assemblée, et sans note.
    let bac = prise(&depot, &kraken, "w", &base, &[("src/b.txt", "autre\n")]);
    let (_, notees) = geler_sous_epingles(&mut assemblage, &bac, &base, ("w", Some(&permis), 3), &pins).unwrap();
    assert!(notees.is_empty(), "{notees:?}");
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn une_note_des_empreintes_qui_ne_s_ecrit_pas_est_le_refus_7012_et_rien_n_est_fusionne() {
    let (racine, depot, kraken, base) = vise("empreinte-note-ratee");
    let profil = profil();
    let mut assemblage = ouvrir(&depot, &kraken, &profil, "v", &base, PREUVE).unwrap();
    let attendue = sha("x\n");
    let pins = [Epingle { tache: "t", fichier: "x.txt", empreinte: &attendue }];
    let bac = prise(&depot, &kraken, "t", &base, &[("x.txt", "x\n")]);
    let (Jouees { verif, .. }, issue) = assemblage.fusionner_et_noter_le_gel(
        &bac,
        &base,
        "t",
        None,
        1,
        &pins,
        &[],
        |_| Ok(()),
        |_, _| Err(io::Error::other("fil en lecture seule")),
        |_, _| panic!("rien ne se note après une note ratée"),
    );
    let refus = issue.unwrap_err();
    assert_eq!((refus.code, verif), (Code::FilInjoignable, None), "{refus}");
    assert!(refus.preuve.contains("fil en lecture seule"), "{refus}");
    assert_eq!((assemblage.tete(), git(&depot, &["rev-parse", "lydite/vague-v"])), (base.as_str(), base.clone()));
    a_sa_tete(&kraken, &base);
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn un_fichier_qui_s_execute_a_l_ouverture_au_gel_est_le_refus_7021_et_la_branche_ne_bouge_pas() {
    let (racine, depot, kraken, base) = vise("ouverture-au-gel");
    let profil = profil();
    let assemblage = ouvrir(&depot, &kraken, &profil, "v", &base, PREUVE).unwrap();
    // La main écrit, dans son bac, un fichier que l'éditeur, l'agent ou le shell lit à la prochaine ouverture ; la
    // tâche a ou non des `fichiers`, qui couvrent même le chemin : le gel est refusé de même, et rien ne se fusionne.
    let permis = chemins(&["src/", ".vscode/", ".mcp.json", "paquets/"]);
    let cas: [(&str, Option<&[String]>, &str, bool); 12] = [
        ("a", Some(&permis), ".vscode/tasks.json", false),
        ("b", None, ".mcp.json", false),
        ("c", None, ".vscode/tasks.json", true),
        ("d", Some(&permis), ".mcp.json", true),
        // Ce que lisent l'éditeur et l'agent vaut dans tout dossier, qu'une personne peut ouvrir seul ; en toute casse.
        ("e", Some(&permis), "paquets/a/.vscode/tasks.json", false),
        ("f", None, "paquets/.MCP.json", false),
        ("l", None, "paquets/.VSCode/tasks.json", false),
        ("g", None, "paquets/a/b/.idea/runConfigurations/x.xml", true),
        // Un fichier à la place du dossier.
        ("h", Some(&permis), "paquets/.idea", false),
        // Les fichiers du shell et de git : à la racine.
        ("i", None, ".bashrc", false),
        ("j", None, ".GitConfig", true),
        ("k", None, ".ripgreprc", false),
    ];
    for (k, (id, fichiers, chemin, commite_puis_ote)) in cas.into_iter().enumerate() {
        let bac = prise(&depot, &kraken, id, &base, &[("src/a.txt", "a\n"), (chemin, "{}")]);
        if commite_puis_ote {
            // Commité puis ôté : l'arbre du gel n'en dit rien, mais la fusion apporterait le commit.
            commiter(&bac);
            fs::remove_file(bac.join(chemin)).unwrap();
        }
        let (Jouees { verif, .. }, issue) = assemblage.assembler(
            &bac,
            &base,
            id,
            fichiers,
            k + 1,
            &[],
            &[],
            |_| Ok(()),
            |_, _| Ok(()),
            |_, _| panic!("rien ne se note"),
        );
        let refus = issue.unwrap_err();
        assert_eq!((refus.code.numero(), verif), (7021, None), "{refus}");
        assert!(refus.preuve.contains(chemin), "{refus}");
        assert!(refus.correction.contains("the merge did not happen"), "{refus}");
        assert_eq!((assemblage.tete(), git(&depot, &["rev-parse", "lydite/vague-v"])), (base.as_str(), base.clone()));
        a_sa_tete(&kraken, &base);
    }
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn changer_un_fichier_d_ouverture_suivi_est_un_7021_et_l_oter_d_un_sous_dossier_non() {
    let (racine, depot, kraken, _) = vise("ouverture-suivie");
    let suivis = ["paquets/a/.mcp.json", "paquets/vieux/.vscode/settings.json", ".mcp.json"];
    for chemin in suivis {
        ecrire(&depot, chemin, "{}");
    }
    commiter(&depot);
    let base = git(&depot, &["rev-parse", "HEAD"]);
    let profil = profil();
    let mut assemblage = ouvrir(&depot, &kraken, &profil, "v", &base, PREUVE).unwrap();
    // Changé sous un dossier, ou ôté de la racine : refusé.
    let change = prise(&depot, &kraken, "a", &base, &[("paquets/a/.mcp.json", "{ }")]);
    let ote = prise(&depot, &kraken, "b", &base, &[]);
    fs::remove_file(ote.join(".mcp.json")).unwrap();
    for (bac, id, chemin) in [(&change, "a", r#": "paquets/a/.mcp.json""#), (&ote, "b", r#": ".mcp.json""#)] {
        let refus = assemblage.fusionner(bac, &base, id, None, 1, |_, _| Ok(())).1.unwrap_err();
        assert_eq!(refus.code.numero(), 7021, "{refus}");
        assert!(refus.preuve.contains(chemin), "{refus}");
    }
    // Un sous-projet retiré avec son `.vscode` ne laisse rien à jouer.
    let retire = prise(&depot, &kraken, "c", &base, &[]);
    fs::remove_dir_all(retire.join("paquets/vieux")).unwrap();
    assemblage.fusionner(&retire, &base, "c", None, 1, |_, _| Ok(())).1.unwrap_or_else(|refus| panic!("{refus}"));
    assert!(!fichiers(&depot, "lydite/vague-v").iter().any(|chemin| chemin.contains("vieux")));
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn un_fichier_de_shell_ou_de_git_sous_un_dossier_n_est_pas_un_7021() {
    let (racine, depot, kraken, base) = vise("ouverture-libre");
    let profil = profil();
    let mut assemblage = ouvrir(&depot, &kraken, &profil, "v", &base, PREUVE).unwrap();
    // Ouvrir ces dossiers ne les joue pas, et un dépôt de réglages les y range. Et deux noms voisins restent libres.
    let libres = [
        ("bash/.bashrc", "a\n"),
        ("bash/.bash_profile", "f\n"),
        ("bash/.profile", "g\n"),
        ("zsh/.zshrc", "h\n"),
        ("zsh/.zprofile", "i\n"),
        ("git/.gitconfig", "b\n"),
        ("git/.gitmodules", "j\n"),
        ("paquets/.ripgreprc", "c\n"),
        ("paquets/mcp.json", "d\n"),
        ("paquets/.vscode.md", "e\n"),
    ];
    let bac = prise(&depot, &kraken, "a", &base, &libres);
    let (_, issue) = assemblage.fusionner(&bac, &base, "a", None, 1, |_, _| Ok(()));
    issue.unwrap_or_else(|refus| panic!("{refus}"));
    let portes = fichiers(&depot, "lydite/vague-v");
    assert!(libres.iter().all(|(chemin, _)| portes.iter().any(|porte| porte == chemin)), "{portes:?}");
    let _ = fs::remove_dir_all(&racine);
}

/// La preuve de la vague de ces essais : elle ne dit que `vague`, pour qu'on la distingue des preuves propres.
const PREUVE_DE_LA_VAGUE: &str = "echo vague";

/// Une preuve propre, comme [`Plan::propres`] la rend : la tâche qui la porte, et sa commande.
fn propre(qui: &str, commande: &str) -> (String, String) {
    (qui.to_string(), commande.to_string())
}

/// Une commande qui exige `texte` dans `fichier`, suivi par git : verte, elle dit `vert-<nom>` ; rouge, `rouge-<nom>`.
/// Les mêmes mots pour `sh` et pour `cmd`.
fn exige(nom: &str, texte: &str, fichier: &str) -> String {
    format!("git grep -q -e {texte} -- {fichier} && echo vert-{nom}|| (echo rouge-{nom}&& exit 1)")
}

/// Une commande qui exige que `fichier` soit là, suivi ou non : verte, elle dit `vert-<nom>` ; rouge, `rouge-<nom>`.
fn exige_le_fichier(nom: &str, fichier: &str) -> String {
    if cfg!(windows) {
        let fichier = fichier.replace('/', "\\");
        format!("if exist {fichier} (echo vert-{nom}) else (echo rouge-{nom}& exit 1)")
    } else {
        format!("if [ -f {fichier} ]; then echo vert-{nom}; else echo rouge-{nom}; exit 1; fi")
    }
}

/// Une commande qui écrit `fichier`, que git ne suit pas encore, et finit verte.
fn ecrit(fichier: &str, texte: &str) -> String {
    if cfg!(windows) {
        format!("echo {texte}> {}", fichier.replace('/', "\\"))
    } else {
        format!("echo {texte} > {fichier}")
    }
}

/// `fusionner_et_noter_le_gel` d'une prise sans `fichiers` ni épingle, qui apporte ces preuves propres : la note d'une
/// fusion que la vague tient garde `(sha, verif)` dans `notees`.
fn fusionner_avec(
    assemblage: &mut Assemblage<'_>,
    (bac, depart, id, k): (&Path, &str, &str, usize),
    propres: &[(String, String)],
    notees: &mut Vec<(String, String)>,
) -> (Jouees, Result<String, Refus>) {
    let noter = |sha: &str, verif: &str| {
        notees.push((sha.to_string(), verif.trim().to_string()));
        Ok(())
    };
    assemblage.fusionner_et_noter_le_gel(bac, depart, id, None, k, &[], propres, |_| Ok(()), |_, _| Ok(()), noter)
}

/// Le `verif` d'une fusion, sans blanc de bord.
fn dit(jouees: &Jouees) -> Option<&str> {
    jouees.verif.as_deref().map(str::trim)
}

#[test]
fn une_preuve_propre_verte_se_rejoue_a_chaque_fusion_et_la_note_garde_la_sortie_de_la_vague() {
    let (racine, depot, kraken, base) = vise("propre-verte");
    let profil = profil();
    let mut assemblage = ouvrir(&depot, &kraken, &profil, "v", &base, PREUVE_DE_LA_VAGUE).unwrap();
    let (mut notees, de_a) = (Vec::new(), exige("a", "de-a", "a.txt"));
    let bac_a = prise(&depot, &kraken, "a", &base, &[("a.txt", "de-a\n")]);
    let (jouees, issue) = fusionner_avec(&mut assemblage, (&bac_a, &base, "a", 1), &[propre("a", &de_a)], &mut notees);
    let tete = issue.unwrap();
    // La preuve de la vague, puis celle de a : deux jeux, dont la dernière sortie est celle de a, et la note porte
    // celle de la vague.
    assert_eq!((dit(&jouees), jouees.heures.len()), (Some("vert-a"), 2));
    assert_eq!(notees, [(tete.clone(), "vague".to_string())]);
    assert_eq!(assemblage.tenues, [propre("a", &de_a)]);
    a_sa_tete(&kraken, &tete);
    // La fusion suivante, qui n'apporte rien, rejoue celle de a : elle est tenue.
    let bac_b = prise(&depot, &kraken, "b", &tete, &[("b.txt", "de-b\n")]);
    let (jouees, issue) = fusionner_avec(&mut assemblage, (&bac_b, &tete, "b", 2), &[], &mut notees);
    let tete = issue.unwrap();
    assert_eq!((dit(&jouees), jouees.heures.len()), (Some("vert-a"), 2));
    assert_eq!(notees.last(), Some(&(tete.clone(), "vague".to_string())));
    assert_eq!(assemblage.tenues, [propre("a", &de_a)]);
    a_sa_tete(&kraken, &tete);
    assert_eq!(journaux(&kraken), Vec::<PathBuf>::new(), "aucun journal ne reste");
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn une_preuve_propre_cassee_par_la_prise_suivante_la_refuse_en_7008_et_la_vague_continue() {
    let (racine, depot, kraken, base) = vise("propre-cassee");
    let profil = profil();
    let mut assemblage = ouvrir(&depot, &kraken, &profil, "v", &base, PREUVE_DE_LA_VAGUE).unwrap();
    let (mut notees, de_a) = (Vec::new(), exige("a", "de-a", "neuf.txt"));
    let bac_a = prise(&depot, &kraken, "a", &base, &[("neuf.txt", "de-a\n")]);
    let tete = fusionner_avec(&mut assemblage, (&bac_a, &base, "a", 1), &[propre("a", &de_a)], &mut notees).1.unwrap();
    // b part de cette tête et réécrit neuf.txt : la preuve de a y rougit. La preuve de b rougirait aussi, partout.
    let bac_b = prise(&depot, &kraken, "b", &tete, &[("neuf.txt", "de-b\n")]);
    let de_b = exige("b", "jamais", "neuf.txt");
    let (jouees, issue) = fusionner_avec(&mut assemblage, (&bac_b, &tete, "b", 2), &[propre("b", &de_b)], &mut notees);
    let refus = issue.unwrap_err();
    assert_eq!(refus.code, Code::PreuveRouge);
    assert!(refus.preuve.starts_with("the proof of task a, replayed after the merge of b: "), "{refus}");
    assert_eq!(refus.correction, CORRECTION_D_UNE_AUTRE);
    // La sortie rendue est celle de la preuve rouge, celle de a ; la preuve de b, rouge aussi, ne se joue pas : deux
    // jeux seulement, celui de la vague et celui de a.
    assert_eq!((dit(&jouees), jouees.heures.len()), (Some("rouge-a"), 2));
    // La fusion refusée ne se note pas, la branche n'a pas bougé, et le worktree est à sa tête.
    assert_eq!(notees.len(), 1, "seule la fusion de a est notée : {notees:?}");
    assert_eq!((assemblage.tete(), git(&depot, &["rev-parse", "lydite/vague-v"])), (tete.as_str(), tete.clone()));
    assert_eq!(assemblage.tenues, [propre("a", &de_a)], "la preuve de b n'est pas retenue");
    a_sa_tete(&kraken, &tete);
    // Une troisième tâche entre encore, et la preuve de a, verte sur la tête, se rejoue avec elle.
    let (bac_c, de_c) = (prise(&depot, &kraken, "c", &tete, &[("c.txt", "de-c\n")]), exige("c", "de-c", "c.txt"));
    let (jouees, issue) = fusionner_avec(&mut assemblage, (&bac_c, &tete, "c", 3), &[propre("c", &de_c)], &mut notees);
    let nouvelle = issue.unwrap();
    assert_eq!((dit(&jouees), jouees.heures.len()), (Some("vert-c"), 3));
    assert_eq!(assemblage.tenues, [propre("a", &de_a), propre("c", &de_c)]);
    assert_eq!((assemblage.tete(), notees.len()), (nouvelle.as_str(), 2));
    a_sa_tete(&kraken, &nouvelle);
    let _ = fs::remove_dir_all(&racine);
}

/// La correction d'une preuve propre rouge, que porte une autre tâche que celle qui entre (7008), mot pour mot.
const CORRECTION_D_UNE_AUTRE: &str = "The task is refused without a retry, and the wave branch did not move: its work \
    turns red a proof that was green, or that proof does not pass again in the wave's folder. If it must undo what \
    that proof checks, remove that proof from the plan, or change it so that it stays green with this work. `lydite \
    rehearse` plays these proofs without any hand.";

/// La correction d'une preuve rouge à la fusion (7008) qui est celle de la vague, ou la preuve propre de la tâche qui
/// entre, mot pour mot.
const CORRECTION_DE_LA_PREUVE_ROUGE: &str = "The task is refused without a retry, and the wave branch did not \
    move. This proof ran in the wave's folder, which does not get the files that git ignores in the hand's sandbox \
    (node_modules, .venv), and keeps those of earlier proofs: a proof that needs them must install them each time. \
    Read the end of its output, then run the task again on the head of the wave.";

#[test]
fn la_preuve_propre_de_la_tache_qui_entre_rouge_sur_la_tete_et_verte_dans_son_bac_est_refusee() {
    let (racine, depot, kraken, base) = vise_avec_fichiers("propre-de-la-prise");
    let profil = profil();
    let mut assemblage = ouvrir(&depot, &kraken, &profil, "v", &base, PREUVE_DE_LA_VAGUE).unwrap();
    // Le bac de a porte `target/fait`, que git ignore : la preuve y est verte, et la tête de la vague ne l'a pas.
    let de_a = exige_le_fichier("a", "target/fait");
    let bac = prise(&depot, &kraken, "a", &base, &[("src/a.txt", "a\n"), ("target/fait", "x")]);
    let journal = kraken.join("verif-dans-son-bac.tmp");
    let (verif, dans_son_bac, ..) = rejouer_a_l_heure(&profil, &de_a, &bac, &journal);
    assert_eq!(dans_son_bac, Ok(()), "verte dans son bac : {verif:?}");
    let mut notees = Vec::new();
    let (jouees, issue) = fusionner_avec(&mut assemblage, (&bac, &base, "a", 1), &[propre("a", &de_a)], &mut notees);
    let refus = issue.unwrap_err();
    assert_eq!(refus.code, Code::PreuveRouge);
    assert!(refus.preuve.starts_with("the proof of task a, replayed after the merge of a: "), "{refus}");
    // La preuve est celle de la tâche qui entre : la correction est celle de la preuve de la vague.
    assert_eq!(refus.correction, CORRECTION_DE_LA_PREUVE_ROUGE);
    assert_eq!((dit(&jouees), jouees.heures.len()), (Some("rouge-a"), 2));
    assert_eq!((notees.len(), assemblage.tenues.len()), (0, 0));
    assert_eq!((assemblage.tete(), git(&depot, &["rev-parse", "lydite/vague-v"])), (base.as_str(), base.clone()));
    a_sa_tete(&kraken, &base);
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn ce_qu_une_preuve_propre_a_ecrit_n_en_verdit_pas_une_autre() {
    let (racine, depot, kraken, base) = vise("propre-ecrite");
    let profil = profil();
    let mut assemblage = ouvrir(&depot, &kraken, &profil, "v", &base, PREUVE_DE_LA_VAGUE).unwrap();
    let mut notees = Vec::new();
    // La preuve de a écrit `genere.txt`, que git ne suit pas, et finit verte.
    let de_a = ecrit("genere.txt", "x");
    let bac_a = prise(&depot, &kraken, "a", &base, &[("a.txt", "a\n")]);
    let tete = fusionner_avec(&mut assemblage, (&bac_a, &base, "a", 1), &[propre("a", &de_a)], &mut notees).1.unwrap();
    // La preuve de b exige ce fichier : elle le trouverait derrière celle de a, qui joue juste avant, si le worktree
    // n'y revenait pas à la fusion entre les deux.
    let de_b = exige_le_fichier("b", "genere.txt");
    let bac_b = prise(&depot, &kraken, "b", &tete, &[("b.txt", "b\n")]);
    let (jouees, issue) = fusionner_avec(&mut assemblage, (&bac_b, &tete, "b", 2), &[propre("b", &de_b)], &mut notees);
    let refus = issue.unwrap_err();
    assert_eq!(refus.code, Code::PreuveRouge);
    assert!(refus.preuve.starts_with("the proof of task b, replayed after the merge of b: "), "{refus}");
    // Les trois jeux ont eu lieu : la vague, celle de a (tenue), puis celle de b, rouge.
    assert_eq!((dit(&jouees), jouees.heures.len()), (Some("rouge-b"), 3));
    assert_eq!((assemblage.tete(), notees.len()), (tete.as_str(), 1));
    a_sa_tete(&kraken, &tete);
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn un_depot_git_qu_une_preuve_propre_a_cree_n_en_verdit_pas_une_autre() {
    let (racine, depot, kraken, base) = vise("propre-imbrique");
    let profil = profil();
    let mut assemblage = ouvrir(&depot, &kraken, &profil, "v", &base, PREUVE_DE_LA_VAGUE).unwrap();
    let mut notees = Vec::new();
    // La preuve de a crée un dépôt git dans un dossier non suivi, et finit verte ; celle de b exige son `.git/HEAD`,
    // qu'elle trouverait derrière celle de a si `clean -fd` laissait ce dossier (git ne descend pas dans un dépôt).
    let de_a = "git init -q imbrique";
    let de_b = exige_le_fichier("b", "imbrique/.git/HEAD");
    let bac = prise(&depot, &kraken, "a", &base, &[("a.txt", "a\n")]);
    let propres = [propre("a", de_a), propre("b", &de_b)];
    let (jouees, issue) = fusionner_avec(&mut assemblage, (&bac, &base, "a", 1), &propres, &mut notees);
    let refus = issue.unwrap_err();
    assert_eq!(refus.code, Code::PreuveRouge);
    assert!(refus.preuve.starts_with("the proof of task b, replayed after the merge of a: "), "{refus}");
    // Les trois jeux ont eu lieu : la vague, celle de a, puis celle de b, rouge.
    assert_eq!((dit(&jouees), jouees.heures.len()), (Some("rouge-b"), 3));
    assert_eq!((assemblage.tete(), notees.len()), (base.as_str(), 0));
    a_sa_tete(&kraken, &base);
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn une_preuve_propre_qui_ne_passe_pas_deux_fois_dans_le_meme_dossier_rougit_a_la_fusion_suivante() {
    let (racine, depot, kraken, base) = vise_avec_fichiers("propre-deux-fois");
    let profil = profil();
    let mut assemblage = ouvrir(&depot, &kraken, &profil, "v", &base, PREUVE_DE_LA_VAGUE).unwrap();
    let mut notees = Vec::new();
    // `mkdir target` crée un dossier que git ignore (`.gitignore` de la base) : le retour du worktree à la fusion le
    // laisse, et la même commande ne passe plus. Verte une première fois, à la fusion de a.
    let de_a = "mkdir target";
    let bac_a = prise(&depot, &kraken, "a", &base, &[("a.txt", "a\n")]);
    let tete = fusionner_avec(&mut assemblage, (&bac_a, &base, "a", 1), &[propre("a", de_a)], &mut notees).1.unwrap();
    assert!(kraken.join("bacs").join("vague-v").join("target").is_dir(), "ce que git ignore reste");
    let bac_b = prise(&depot, &kraken, "b", &tete, &[("b.txt", "b\n")]);
    let (jouees, issue) = fusionner_avec(&mut assemblage, (&bac_b, &tete, "b", 2), &[], &mut notees);
    let refus = issue.unwrap_err();
    assert_eq!(refus.code, Code::PreuveRouge);
    assert!(refus.preuve.starts_with("the proof of task a, replayed after the merge of b: "), "{refus}");
    assert_eq!(refus.correction, CORRECTION_D_UNE_AUTRE);
    assert_eq!(jouees.heures.len(), 2);
    assert_eq!((assemblage.tete(), notees.len()), (tete.as_str(), 1));
    a_sa_tete(&kraken, &tete);
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn une_commande_redite_par_deux_taches_se_joue_une_fois_par_fusion() {
    let (racine, depot, kraken, base) = vise("propre-redite");
    let profil = profil();
    let mut assemblage = ouvrir(&depot, &kraken, &profil, "v", &base, PREUVE_DE_LA_VAGUE).unwrap();
    // La commande ajoute une ligne à un fichier hors du worktree à chaque jeu.
    let compteur = racine.join("compteur.txt");
    let commande = format!("echo x>> \"{}\"", compteur.display());
    let lignes = || fs::read_to_string(&compteur).unwrap_or_default().lines().count();
    let mut notees = Vec::new();
    let bac_a = prise(&depot, &kraken, "a", &base, &[("a.txt", "a\n")]);
    let tete = fusionner_avec(&mut assemblage, (&bac_a, &base, "a", 1), &[propre("a", &commande)], &mut notees);
    let (jouees, tete) = (tete.0, tete.1.unwrap());
    assert_eq!((lignes(), jouees.heures.len()), (1, 2));
    // b porte la même commande : une fois par fusion, non deux, et rien de plus à retenir.
    let bac_b = prise(&depot, &kraken, "b", &tete, &[("b.txt", "b\n")]);
    let propres = [propre("b", &commande)];
    let (jouees, issue) = fusionner_avec(&mut assemblage, (&bac_b, &tete, "b", 2), &propres, &mut notees);
    let tete = issue.unwrap();
    assert_eq!((lignes(), jouees.heures.len()), (2, 2));
    assert_eq!(assemblage.tenues, [propre("a", &commande)]);
    a_sa_tete(&kraken, &tete);
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn la_derniere_preuve_propre_qui_recrit_un_fichier_suivi_et_en_laisse_un_neuf_laisse_la_vague_propre() {
    let (racine, depot, kraken, base) = vise_avec_fichiers("propre-sale");
    let profil = profil();
    let mut assemblage = ouvrir(&depot, &kraken, &profil, "v", &base, PREUVE_DE_LA_VAGUE).unwrap();
    let mut notees = Vec::new();
    // La preuve récrit `src/a.txt`, suivi, et laisse `neuf.txt`, que git ne suit pas : elle finit verte.
    let sale = format!("{} && {}", ecrit("src/a.txt", "change"), ecrit("neuf.txt", "x"));
    let bac = prise(&depot, &kraken, "a", &base, &[("b.txt", "b\n")]);
    let (jouees, issue) = fusionner_avec(&mut assemblage, (&bac, &base, "a", 1), &[propre("a", &sale)], &mut notees);
    let tete = issue.unwrap();
    assert_eq!(jouees.heures.len(), 2);
    // Le worktree de la vague est revenu à la fusion : rien de changé, rien de neuf. `ranger` peut le retirer.
    a_sa_tete(&kraken, &tete);
    assert_eq!(git(&kraken.join("bacs").join("vague-v"), &["show", "HEAD:src/a.txt"]), "a");
    let _ = fs::remove_dir_all(&racine);
}

/// Un fichier que chaque entrée protégée d'office couvre, écrit ici en entier : ce qu'une main ne change pas, que le
/// profil ait ou non une clé `proteges`.
const D_OFFICE: [&str; 16] = [
    ".agents/hooks.json",
    ".agents/skills/x/SKILL.md",
    ".codex/config.toml",
    ".cursor/rules/x.mdc",
    ".cursorrules",
    ".gemini/settings.json",
    ".hermes.md",
    ".hermes/skills/x/SKILL.md",
    ".vibe/agents/x.toml",
    "AGENTS.md",
    "AGENTS.override.md",
    "CLAUDE.local.md",
    "CLAUDE.md",
    "GEMINI.md",
    "HERMES.md",
    "lydite.project",
];

/// Les chemins que nomme la preuve d'un refus 7018, et sa correction.
fn nommes(refus: Refus) -> (Vec<String>, String) {
    assert_eq!(refus.code, Code::CheminProtege, "{refus}");
    let (_, liste) = refus.preuve.split_once(" changed protected paths: ").unwrap_or_else(|| panic!("{refus}"));
    (liste.split(", ").map(|nom| nom.trim_matches('"').to_string()).collect(), refus.correction)
}

#[test]
fn ce_qui_commande_des_agents_est_le_refus_7018_sans_la_cle_proteges_et_a_toute_profondeur() {
    let (racine, depot, kraken, base) = vise_avec_fichiers("office");
    for (rang, dossier) in ["", "sous/", "un/deux/trois/"].into_iter().enumerate() {
        let poses: Vec<String> = D_OFFICE.iter().map(|nom| format!("{dossier}{nom}")).collect();
        let ecrits: Vec<(&str, &str)> = poses.iter().map(|nom| (nom.as_str(), "neuf\n")).collect();
        let bac = prise(&depot, &kraken, &format!("t{rang}"), &base, &ecrits);
        // Sans la clé, avec elle, et même sans aucun chemin du profil : c'est le code qui les protège, pas le profil.
        for proteges in [profil().proteges(), profil().avec_proteges(&["vendor/"]).proteges(), &[]] {
            let (vus, correction) = nommes(proteges_tenus(&bac, &base, "t", proteges).unwrap_err());
            assert_eq!(vus, poses, "{proteges:?}");
            // Le conseil dit qui change un tel fichier, et où : aucun profil ne l'ouvre.
            for mots in [
                "no hand may change a file that instructs agents",
                "with the agent they work with",
                "in a pull request",
            ] {
                assert!(correction.contains(mots), "{mots} : {correction}");
            }
        }
    }
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn une_autre_casse_du_nom_est_le_meme_fichier() {
    let (racine, depot, kraken, base) = vise_avec_fichiers("office-casse");
    let poses = [
        ".Agents/Skills/x/SKILL.md",
        ".CODEX/config.toml",
        ".CursorRules",
        "Lydite.Project",
        "agents.MD",
        "sous/Claude.md",
        "sous/gemini.md",
    ];
    let bac = prise(&depot, &kraken, "t", &base, &poses.map(|nom| (nom, "neuf\n")));
    assert_eq!(nommes(proteges_tenus(&bac, &base, "t", profil().proteges()).unwrap_err()).0, poses);
    let _ = fs::remove_dir_all(&racine);
}

/// Windows ôte les points et les blancs de fin d'un nom : écrit sous Linux, `AGENTS.md.` y serait `AGENTS.md`.
#[cfg(unix)]
#[test]
fn un_nom_suivi_de_points_ou_de_blancs_est_le_meme_fichier_sous_windows() {
    let (racine, depot, kraken, base) = vise_avec_fichiers("office-points");
    let poses = [".agents./skills /x/SKILL.md", "AGENTS.md.", "sous/CLAUDE.md "];
    let bac = prise(&depot, &kraken, "t", &base, &poses.map(|nom| (nom, "neuf\n")));
    assert_eq!(nommes(proteges_tenus(&bac, &base, "t", profil().proteges()).unwrap_err()).0, poses);
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn un_nom_qui_ressemble_a_un_nom_protege_reste_libre() {
    let (racine, depot, kraken, base) = vise_avec_fichiers("office-voisins");
    let libres = [
        ".agents/autre",
        ".agents/skillset/y",
        ".cursor/autre",
        "AGENTS.md.bak",
        "AGENTS.txt",
        "MES-AGENTS.md",
        "agents/skills/x.md",
        "codex/a.txt",
        "docs/CLAUDE.md5",
        "hermes/a.py",
        "lydite.projects",
        "vibe.toml",
    ];
    let bac = prise(&depot, &kraken, "t", &base, &libres.map(|nom| (nom, "libre\n")));
    assert_eq!(proteges_tenus(&bac, &base, "t", profil().proteges()), Ok(()));
    let profil = profil();
    let mut assemblage = ouvrir(&depot, &kraken, &profil, "v", &base, PREUVE).unwrap();
    let sha = assemblage.fusionner(&bac, &base, "t", None, 1, |_, _| Ok(())).1.unwrap();
    assert!(libres.iter().all(|nom| fichiers(&depot, &sha).contains(&nom.to_string())));
    let _ = fs::remove_dir_all(&racine);
}

/// Comme [`vise_avec_fichiers`], la base suivant de plus `AGENTS.md`, `sous/CLAUDE.md` et une leçon.
fn vise_avec_consignes(nom: &str) -> (PathBuf, PathBuf, PathBuf, String) {
    let (racine, depot, kraken, _) = vise_avec_fichiers(nom);
    for chemin in ["AGENTS.md", "sous/CLAUDE.md", ".agents/skills/x/SKILL.md"] {
        ecrire(&depot, chemin, "consigne\n");
    }
    commiter(&depot);
    let base = git(&depot, &["rev-parse", "HEAD"]);
    (racine, depot, kraken, base)
}

#[test]
fn une_commande_qui_change_une_consigne_est_vue_comme_une_edition() {
    let (racine, depot, kraken, base) = vise_avec_consignes("office-commandes");
    let juge = |bac: &Path| nommes(proteges_tenus(bac, &base, "t", profil().proteges()).unwrap_err()).0;
    // Changée, effacée, renommée par git, commitée par la main.
    let change = prise(&depot, &kraken, "change", &base, &[("AGENTS.md", "autre\n")]);
    assert_eq!(juge(&change), ["AGENTS.md"]);
    let efface = prise(&depot, &kraken, "efface", &base, &[]);
    fs::remove_file(efface.join("sous/CLAUDE.md")).unwrap();
    assert_eq!(juge(&efface), ["sous/CLAUDE.md"]);
    let renomme = prise(&depot, &kraken, "renomme", &base, &[]);
    git(&renomme, &["mv", "AGENTS.md", "notes.md"]);
    git(&renomme, &["mv", "src/a.txt", "src/GEMINI.md"]);
    assert_eq!(juge(&renomme), ["AGENTS.md", "src/GEMINI.md"]);
    let commite = prise(&depot, &kraken, "commite", &base, &[("sous/CLAUDE.md", "autre\n")]);
    commiter(&commite);
    assert_eq!(juge(&commite), ["sous/CLAUDE.md"]);
    // Un fichier à la place d'un dossier protégé, ou du dossier qui le contient : les leçons ne sont plus les mêmes.
    for (rang, place) in [".agents", ".agents/skills"].into_iter().enumerate() {
        let bac = prise(&depot, &kraken, &format!("place{rang}"), &base, &[]);
        fs::remove_dir_all(bac.join(place)).unwrap();
        ecrire(&bac, place, "un fichier\n");
        assert_eq!(juge(&bac), [place, ".agents/skills/x/SKILL.md"]);
    }
    // Un dépôt imbriqué à la place d'un tel dossier : git le dit d'un seul nom, avec une barre finale.
    let imbrique = prise(&depot, &kraken, "imbrique", &base, &[("sous/.agents/skills/y/SKILL.md", "autre\n")]);
    git(&imbrique.join("sous/.agents"), &["init", "-q"]);
    assert_eq!(juge(&imbrique), ["sous/.agents/"]);
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn un_lien_n_ouvre_pas_une_consigne() {
    let (racine, depot, kraken, base) = vise_avec_consignes("office-liens");
    let juge = |bac: &Path| nommes(proteges_tenus(bac, &base, "t", profil().proteges()).unwrap_err()).0;
    // Écrire par un lien qui mène à la consigne la change : git la dit changée sous son nom.
    let par_un_lien = prise(&depot, &kraken, "par", &base, &[]);
    if lier(&par_un_lien.join("AGENTS.md"), &par_un_lien.join("notes.md")) {
        fs::write(par_un_lien.join("notes.md"), "autre\n").unwrap();
        assert_eq!(juge(&par_un_lien), ["AGENTS.md"]);
    }
    // Un lien posé au nom protégé, ou au nom d'un dossier qui en contient un, ferait lire un autre texte.
    let au_nom = prise(&depot, &kraken, "nom", &base, &[("libre/skills/y/SKILL.md", "autre\n")]);
    if lier(&au_nom.join("src/a.txt"), &au_nom.join("GEMINI.md"))
        && lier(&au_nom.join("libre"), &au_nom.join("sous/.agents"))
    {
        assert_eq!(juge(&au_nom), ["GEMINI.md", "sous/.agents"]);
    }
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn le_gel_refuse_ce_qui_commande_des_agents_et_rien_n_est_fusionne() {
    let (racine, depot, kraken, base) = vise_avec_consignes("office-gel");
    let profil = profil();
    let mut assemblage = ouvrir(&depot, &kraken, &profil, "v", &base, PREUVE).unwrap();
    let changes = [("AGENTS.md", "autre\n"), ("sous/profond/lydite.project", "neuf\n"), ("src/a.txt", "ok\n")];
    let bac = prise(&depot, &kraken, "t", &base, &changes);
    // Des `fichiers` qui les couvrent ne les ouvrent pas ; une tâche sans `fichiers` en est bornée de même.
    let permis = chemins(&["AGENTS.md", "sous/", "src/"]);
    for permis in [Some(&permis[..]), None] {
        let (_, issue) = assemblage.fusionner(&bac, &base, "t", permis, 1, |_, _| panic!("rien ne se note"));
        let (vus, correction) = nommes(issue.unwrap_err());
        assert_eq!(vus, ["AGENTS.md", "sous/profond/lydite.project"]);
        assert!(correction.starts_with("The task is refused and nothing of it is merged."), "{correction}");
        assert!(correction.contains("no hand may change a file that instructs agents"), "{correction}");
        assert_eq!((assemblage.tete(), git(&depot, &["rev-parse", "lydite/vague-v"])), (base.as_str(), base.clone()));
    }
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn une_butee_au_nom_d_une_consigne_que_le_profil_protege_aussi_ne_compte_toujours_pas() {
    // Un profil qui nomme déjà `AGENTS.md` : le mur de Claude Code y pose sa butée, que personne n'a écrite.
    let (racine, depot, kraken, base) = vise_avec_fichiers("office-butee");
    let bac = prise(&depot, &kraken, "t", &base, &[("AGENTS.md", ""), ("src/a.txt", "ok\n")]);
    regler_ecriture(&bac, "AGENTS.md", false);
    let nomme = profil().avec_proteges(&["AGENTS.md"]);
    assert_eq!(proteges_tenus(&bac, &base, "t", nomme.proteges()), Ok(()));
    regler_ecriture(&bac, "AGENTS.md", true);
    assert_eq!(nommes(proteges_tenus(&bac, &base, "t", nomme.proteges()).unwrap_err()).0, ["AGENTS.md"]);
    let _ = fs::remove_dir_all(&racine);
}
