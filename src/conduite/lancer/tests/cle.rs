//! La clé du fournisseur dans ce qu'une main de la sorte `commande` laisse : cherchée avant toute note et tout gel,
//! elle refuse la tâche (7023). Aucune main de cette sorte ne part encore : ces essais posent dans son bac ce qu'elle y
//! laisserait, et donnent à la vague le message qu'elle rendrait.

use super::*;
use std::ffi::OsString;

/// Ce qui ouvre toutes les clés d'un fournisseur connu : un travail honnête peut en parler.
const PREFIXE: &str = "sk-or-v1-";

/// Une fausse clé de ce fournisseur, assemblée à l'exécution : aucune ligne du dépôt n'a la forme d'une clé.
fn cle() -> String {
    format!("{PREFIXE}{}-wxyz", "leurre".repeat(6))
}

/// La même, telle que Hermes Agent l'écrit dans la copie d'une demande ratée : ses huit premiers signes, trois points,
/// ses quatre derniers.
const MASQUEE: &str = "sk-or-v1...wxyz";

/// Un profil de cette sorte.
fn commande() -> String {
    let conducteur = if cfg!(windows) { r"C:\conducteur.py" } else { "/conducteur.py" };
    format!(
        "sorte = commande\nprogramme = python\nconducteur = {conducteur}\napi = https://api.exemple.test/v1\n\
         cle = CLE_ESSAI\nmodele = m\nprix = m 1 2\nplafond = 1\nmur = natif\n"
    )
}

/// Un dépôt dont la base porte `suivi.txt`, et la clé dans `intact.txt` et `efface.txt`, qui ignore `ignore/` ; un
/// dossier de Lydite, et le bac d'une main, que chaque essai garnit de ce qu'elle y laisserait.
struct Banc {
    racine: PathBuf,
    depot: PathBuf,
    kraken: PathBuf,
    base: String,
    bac: PathBuf,
}

/// Ce que la vague a fait d'un message : son issue, et l'histoire que le fil en raconte.
struct Vu {
    main: String,
    issue: Result<Pris, String>,
    histoire: Vec<String>,
}

impl Banc {
    fn neuf(nom: &str) -> Banc {
        let racine = racine(nom);
        let (depot, kraken) = (depot(&racine), racine.join("lydite"));
        fs::create_dir_all(&kraken).unwrap();
        for (fichier, contenu) in
            [("suivi.txt", "vieux\n"), ("intact.txt", &cle()), ("efface.txt", &cle()), (".gitignore", "ignore/\n")]
        {
            ecrire(&depot, fichier, contenu);
        }
        git(&depot, &["add", "-A"]);
        git(&depot, &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "base"]);
        let base = base_du_depot(&depot).unwrap();
        let bac = bac(&depot, &kraken, "main-v-1", &base).unwrap();
        Banc { racine, depot, kraken, base, bac }
    }

    /// Le profil de ce texte, sa variable `CLE_ESSAI` valant `valeur`.
    fn profil(&self, texte: &str, valeur: &str) -> Profil {
        let mut profil = profil_declare(texte, &self.kraken, &self.depot);
        profil.fournir(|nom| (nom == "CLE_ESSAI").then(|| OsString::from(valeur))).unwrap();
        profil
    }

    /// Donne à une vague neuve le message `rendu` de la première tentative de sa main.
    fn recevoir(&self, profil: &Profil, rendu: Rendu) -> Vu {
        self.recevoir_de(1, profil, rendu)
    }

    /// Donne à une vague neuve le message `rendu` de cette tentative de sa main, partie dans le bac. Une relance, s'il
    /// en part une, va jusqu'au bout.
    fn recevoir_de(&self, tentative: usize, profil: &Profil, rendu: Rendu) -> Vu {
        let (id, plan) = (lot(), Plan::copies("objectif", None, 1));
        let mut vague = vague_d_une_copie(&id, &self.depot, &self.kraken, profil, &plan, &self.base);
        let main = vague.main(1);
        for avant in 1..tentative {
            vague.baux.ouvrir(1, Instant::now(), BAIL).unwrap();
            vague.baux.conclure(1, avant).unwrap();
            vague.precedentes[0] = Some("rouge".into());
        }
        vague.baux.ouvrir(1, Instant::now(), BAIL).unwrap();
        let (bac, depart, echeance) = (self.bac.clone(), self.base.clone(), instant(maintenant()));
        vague.taches[0] = Etat::Partie { bac, depart, echeance };
        vague.en_vol.push((1, tentative));
        let (envoi, reception) = mpsc::channel();
        thread::scope(|s| {
            vague.recevoir(s, &envoi, Message { main: 1, tentative, rendu });
            while !vague.en_vol.is_empty() {
                let message = reception.recv().unwrap();
                vague.recevoir(s, &envoi, message);
            }
        });
        let Etat::Finie(issue) = mem::replace(&mut vague.taches[0], Etat::Attente) else { panic!("une tâche finie") };
        Vu { main, issue, histoire: self.histoire(&id) }
    }

    /// Une main qui répond ce texte, et dont la preuve rejouée est verte.
    fn repondre(&self, profil: &Profil, texte: &str) -> Vu {
        self.recevoir(profil, (None, None, prise(texte), None, Vec::new()))
    }

    /// Ce que le fil raconte de la vague `id`.
    fn histoire(&self, id: &str) -> Vec<String> {
        let evenements: Vec<Evenement> = fil(&self.kraken).into_iter().filter(|e| e.vague() == id).collect();
        histoire(&evenements)
    }

    /// Tout ce que Lydite a écrit hors des bacs : le fil, et les consignes des mains.
    fn ecrit(&self) -> String {
        let consignes = self.kraken.join("consignes");
        let consignes = if consignes.is_dir() { trouves(&consignes, &|_| true) } else { Vec::new() };
        let lire = |chemin: &PathBuf| fs::read_to_string(chemin).unwrap();
        lire(&self.kraken.join("fil.jsonl")) + &consignes.iter().map(lire).collect::<String>()
    }
}

impl Drop for Banc {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.racine);
    }
}

fn prise(sortie: &str) -> Result<Pris, Echec> {
    Ok(Pris { sortie: sortie.into(), prouve: true })
}

/// La tâche est refusée en 7023 sans relance, dès cette tentative : le refus nomme ce lieu et la variable, dit de
/// révoquer la clé, et ne la redit pas.
fn refusee_pour_sa_cle(vu: &Vu, lieu: &str, cle: &str) {
    let texte = refusee(&vu.main, &vu.issue, 7023);
    let dit = format!("the provider's key, which CLE_ESSAI holds, is in {lieu}, whole or masked");
    assert!(texte.contains(&dit) && texte.contains("Revoke this key at your provider"), "{lieu} : {texte}");
    assert!(!texte.contains(cle) && !texte.contains(MASQUEE), "{texte}");
    assert_eq!(vu.histoire, ["fin 1 Rouge Constate", "refus 7023"], "{lieu}");
}

#[test]
fn la_cle_dans_ce_que_la_main_rend_refuse_la_tache_avant_toute_note() {
    let (banc, cle) = (Banc::neuf("cle-rendue"), cle());
    let profil = banc.profil(&commande(), &cle);
    let avec = format!("avant {cle} après");
    let reponse = "its answer or its error";
    let rouge = Evenement::Rouge {
        vague: "v".into(),
        main: 1,
        tentative: 1,
        base: banc.base.clone(),
        fichiers: vec![format!("t.txt {}", "0".repeat(64))],
        verif: avec.clone(),
    };
    // Verte ou rouge, contredite, coupée, tuée ou au plafond : à chaque issue son texte, et la sortie de ses preuves.
    let cas: [(&str, Rendu); 10] = [
        ("the output of its proof", (None, Some(avec.clone()), prise("fait"), None, Vec::new())),
        ("the output of its red-first test", (None, Some("vert".into()), prise("fait"), Some(rouge), Vec::new())),
        (reponse, (None, None, prise(&avec), None, Vec::new())),
        (reponse, (None, None, prise(&format!("HTTP 401, {MASQUEE}")), None, Vec::new())),
        (reponse, (None, None, Err(Echec::Impossible(avec.clone())), None, Vec::new())),
        (reponse, (None, None, Err(Echec::Contredite(avec.clone())), None, Vec::new())),
        (reponse, (None, None, Err(Echec::Coupure(529, avec.clone())), None, Vec::new())),
        (reponse, (None, None, Err(Echec::Tuee(avec.clone())), None, Vec::new())),
        (reponse, (None, None, Err(Echec::Plafond(avec.clone())), None, Vec::new())),
        (reponse, (None, None, Err(Echec::Erreur(avec.clone())), None, Vec::new())),
    ];
    for (lieu, rendu) in cas {
        refusee_pour_sa_cle(&banc.recevoir(&profil, rendu), lieu, &cle);
    }
    // À la relance de même : refusée, et non classée comme après deux rouges.
    let vu = banc.recevoir_de(2, &profil, (None, None, prise(&cle), None, Vec::new()));
    refusee(&vu.main, &vu.issue, 7023);
    assert_eq!(vu.histoire, ["fin 2 Rouge Constate", "refus 7023"]);
    let ecrit = banc.ecrit();
    assert!(!ecrit.contains(&cle) && !ecrit.contains(MASQUEE), "{ecrit}");
}

#[test]
fn la_cle_trouvee_la_main_reste_comptee_et_sa_version_n_entre_pas_au_fil() {
    let (banc, cle) = (Banc::neuf("cle-comptee"), cle());
    let profil = banc.profil(&commande(), &cle);
    let version = Some(format!("agent 1.0 ({MASQUEE})"));
    // La clé dans la version seule, puis dans la réponse d'abord : la version ne passe pas non plus.
    for (reponse, lieu) in [("fait", "the version it gives"), (cle.as_str(), "its answer or its error")] {
        let constat = Constat { version: version.clone(), ..Constat::default() };
        let vu = banc.recevoir(&profil, (Some(constat), None, prise(reponse), None, Vec::new()));
        assert!(refusee(&vu.main, &vu.issue, 7023).contains(&format!("is in {lieu}")), "{:?}", vu.issue);
        assert_eq!(vu.histoire, ["constat 1", "usage 1 m Estime", "fin 1 Rouge Constate", "refus 7023"]);
    }
    let ecrit = banc.ecrit();
    assert!(!ecrit.contains(&cle) && !ecrit.contains(MASQUEE), "{ecrit}");
}

#[test]
fn la_cle_dans_un_fichier_change_ou_dans_son_nom_refuse_la_tache() {
    let (banc, cle) = (Banc::neuf("cle-fichiers"), cle());
    let profil = banc.profil(&commande(), &cle);
    let binaire = [b"\xff\xfe\0", cle.as_bytes(), b"\0\xff"].concat();
    // Un gros fichier où la clé passe un mébioctet : un lecteur par morceaux ne la coupe pas en deux.
    let gros = format!("{}{cle}\n", "x".repeat((1 << 20) - 10));
    let nomme = |nom: &str| format!("the file {nom}, which it changed");
    let cas = [
        ("neuf.txt".to_string(), format!("K = \"{cle}\"\n").into_bytes(), nomme("neuf.txt")),
        ("suivi.txt".into(), format!("vieux\n{cle}\n").into_bytes(), nomme("suivi.txt")),
        ("sous/binaire.bin".into(), binaire, nomme("sous/binaire.bin")),
        ("gros.txt".into(), gros.into_bytes(), nomme("gros.txt")),
        ("journal.txt".into(), format!("HTTP 401, {MASQUEE}\n").into_bytes(), nomme("journal.txt")),
        (format!("{cle}.txt"), b"rien\n".to_vec(), "the name of a file it changed".into()),
        (format!("{cle}/f.txt"), b"rien\n".to_vec(), "the name of a file it changed".into()),
    ];
    let laisser = |nom: &str, contenu: &[u8], verdict| {
        let chemin = banc.bac.join(nom);
        fs::create_dir_all(chemin.parent().unwrap()).unwrap();
        fs::write(&chemin, contenu).unwrap();
        let vu = banc.recevoir(&profil, (None, None, verdict, None, Vec::new()));
        fs::remove_file(chemin).unwrap();
        vu
    };
    for (nom, contenu, lieu) in cas {
        refusee_pour_sa_cle(&laisser(&nom, &contenu, prise("fait")), &lieu, &cle);
    }
    // De même après une tentative rouge, que Lydite relancerait dans le même bac.
    let vu = laisser("neuf.txt", cle.as_bytes(), Err(Echec::Erreur("rouge".into())));
    refusee_pour_sa_cle(&vu, &nomme("neuf.txt"), &cle);
}

/// Git garde d'un lien sa cible, que la main a écrite ; ce qu'il y a au bout, elle ne l'a pas changé.
#[cfg(unix)]
#[test]
fn la_cle_dans_la_cible_d_un_lien_refuse_la_tache_et_au_bout_du_lien_non() {
    let (banc, cle) = (Banc::neuf("cle-lien"), cle());
    let profil = banc.profil(&commande(), &cle);
    let lie_a = |cible: &str| {
        std::os::unix::fs::symlink(cible, banc.bac.join("lien")).unwrap();
        let vu = banc.repondre(&profil, "fait");
        fs::remove_file(banc.bac.join("lien")).unwrap();
        vu
    };
    refusee_pour_sa_cle(&lie_a(&cle), "the file lien, which it changed", &cle);
    assert_eq!(lie_a("intact.txt").issue.map(|pris| pris.sortie), Ok("fait".to_string()));
}

#[test]
fn un_travail_honnete_passe_meme_s_il_parle_du_prefixe_de_la_cle() {
    let banc = Banc::neuf("cle-honnete");
    let profil = banc.profil(&commande(), &cle());
    let dit = format!("Keys here start with {PREFIXE}, shown as sk-or-v1... ; CLE_ESSAI holds one ending in wxyz.");
    // De la clé, que la base porte dans deux fichiers, rien n'entre avec ce travail : `intact.txt` n'a pas changé,
    // `efface.txt` n'est plus là, et ce que git ignore, le gel ne le prend pas.
    ecrire(&banc.bac, "neuf.txt", &dit);
    ecrire(&banc.bac, "suivi.txt", "neuf\n");
    ecrire(&banc.bac, "ignore/cle.txt", &cle());
    fs::remove_file(banc.bac.join("efface.txt")).unwrap();
    let vu = banc.recevoir(&profil, (None, Some(dit.clone()), prise(&dit), None, Vec::new()));
    assert_eq!(vu.issue.map(|pris| pris.sortie), Ok(dit));
    assert_eq!(vu.histoire, ["fin 1 Vert Constate", "verdict Prise Constate"]);
}

#[test]
fn ce_qui_se_cherche_suit_la_longueur_de_la_cle_et_jamais_ses_seuls_huit_premiers_signes() {
    let banc = Banc::neuf("cle-formes");
    let longue = cle();
    // La valeur de la variable ; ce qui refuse ; ce qui passe.
    let cas: [(&str, &[&str], &[&str]); 4] = [
        // Elle commence comme toutes celles de son fournisseur. Les blancs de ses bords n'en sont pas.
        (&format!(" {longue}\r\n"), &[&longue, MASQUEE], &["sk-or-v1", PREFIXE, "sk-or-v1...", "...wxyz"]),
        // Elle ne commence comme aucune autre : ses huit premiers signes seuls passent de même.
        ("leurre-sans-prefixe-abcd", &["leurre-sans-prefixe-abcd", "leurre-s...abcd"], &["leurre-s", "...abcd"]),
        // Treize signes : la plus courte que Hermes montre en partie. Douze : il n'en écrit rien, et elle ne se cherche
        // qu'entière.
        ("leurre-courte", &["leurre-courte", "leurre-c...urte"], &["leurre-c"]),
        ("leurre-court", &["leurre-court"], &["leurre-c...ourt", "***"]),
    ];
    for (valeur, refusent, passent) in cas {
        let profil = banc.profil(&commande(), valeur);
        for texte in refusent {
            refusee(texte, &banc.repondre(&profil, &format!("<{texte}>")).issue, 7023);
        }
        for texte in passent {
            let issue = banc.repondre(&profil, &format!("<{texte}>")).issue;
            assert!(issue.is_ok(), "« {texte} » passe sous « {valeur} » : {issue:?}");
        }
    }
}

#[test]
fn sous_claude_code_la_meme_reponse_entre_au_fil_comme_avant() {
    // Le raccourci de `tenter` : ce qu'une main Claude Code écrit entre au fil tel quel, chez Anthropic comme ailleurs.
    let (banc, cle) = (Banc::neuf("cle-claude"), cle());
    let ailleurs = "sorte = claude\napi = https://api.exemple.test/v1\ncle = CLE_ESSAI\nprix = sonnet 1 2\n";
    for texte in [ailleurs, "sorte = claude\n"] {
        let vu = banc.repondre(&banc.profil(texte, &cle), &cle);
        assert_eq!(vu.issue.map(|pris| pris.sortie).as_ref(), Ok(&cle));
        assert_eq!(vu.histoire, ["fin 1 Vert Constate", "verdict Prise Constate"]);
    }
    assert_eq!(banc.ecrit().matches(&cle).count(), 2);
}

#[test]
fn un_resultat_perime_ne_met_pas_la_cle_au_fil() {
    let (banc, cle) = (Banc::neuf("cle-perimee"), cle());
    let (profil, plan) = (banc.profil(&commande(), &cle), Plan::copies("objectif", None, 1));
    let mut vague = vague_d_une_copie("v", &banc.depot, &banc.kraken, &profil, &plan, &banc.base);
    vague.baux.ouvrir(1, Instant::now(), Duration::ZERO).unwrap();
    assert_eq!(vague.baux.expirer(Instant::now() + Duration::from_secs(1)), [(1, 1)]);
    vague.taches[0] = Etat::Finie(Err("refused (7004): trop tard".into()));
    let rendu = (None, Some(cle.clone()), prise(&cle), None, Vec::new());
    let (envoi, _recu) = mpsc::channel();
    thread::scope(|s| vague.recevoir(s, &envoi, Message { main: 1, tentative: 1, rendu }));
    assert_eq!(banc.histoire("v"), ["périmée 1 Rouge Constate"]);
    assert!(!banc.ecrit().contains(&cle), "{}", banc.ecrit());
}

#[test]
fn un_bac_que_git_ne_lit_plus_ne_donne_pas_une_prise() {
    // Rien ne montre alors que la clé n'y est pas : la tentative rougit, et la garde d'avant la relance refuse la
    // tâche.
    let banc = Banc::neuf("cle-git-muet");
    fs::remove_dir_all(banc.depot.join(".git").join("worktrees").join(nom(&banc.bac))).unwrap();
    let vu = banc.repondre(&banc.profil(&commande(), &cle()), "fait");
    refusee(&vu.main, &vu.issue, 7009);
    assert_eq!(vu.histoire, ["fin 1 Rouge Constate", "refus 7009"]);
}

#[test]
fn une_vague_lancee_refuse_cette_tache_des_sa_premiere_tentative_et_mene_les_autres() {
    let (banc, cle) = (Banc::neuf("cle-vague"), cle());
    let profil = banc.profil(&commande(), &cle);
    // Aucune de ces deux mains ne part : le bac de la première porte déjà la clé, comme si elle l'y avait laissée.
    let preparer = |bac: &Path| {
        if nom(bac).ends_with("-1") {
            ecrire(bac, "neuf.txt", &cle);
        }
        Ok(())
    };
    let liens = Liens { preparation: Some(&preparer), ..Liens::default() };
    let plan = Plan::copies("objectif", None, 2);
    let menee = lancer_avec(&banc.depot, &banc.kraken, &profil, &plan, BAIL, &banc.base, liens).unwrap();
    refusee(&menee.issues[0].0, &menee.issues[0].1, 7023);
    assert!(menee.issues[1].1.as_ref().is_err_and(|erreur| erreur.starts_with("hand: no program to start")));
    let evenements = fil(&banc.kraken);
    assert_eq!(histoire_de(&evenements, 1), ["bail 1", "début 1", "fin 1 Rouge Constate", "refus 7023"]);
    assert_eq!(histoire_de(&evenements, 2).last().map(String::as_str), Some("verdict Classee Constate"));
}
