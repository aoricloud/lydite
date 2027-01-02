//! La clé du fournisseur dans ce qu'une main de la sorte `commande` laisse : cherchée avant toute note et tout gel,
//! elle refuse la tâche (7023). Aucune main ne part ici : ces essais posent dans son bac ce qu'elle y
//! laisserait, et donnent à la vague le message qu'elle rendrait.

use super::*;
use crate::coeur::cles::{masquer, queue_sans_couper};
use crate::coeur::erreur::queue;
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

/// Ce que dit le refus d'une clé qui est un nom de fichier.
const NOM: &str = "the name of a file changed in its sandbox";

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

    /// Le message de sa main, partie dans le bac.
    fn message(&self, tentative: usize, rendu: Rendu) -> Message {
        Message { main: 1, tentative, bac: self.bac.clone(), depart: self.base.clone(), rendu }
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
            vague.recevoir(s, &envoi, self.message(tentative, rendu));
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
    // Ces bacs sont partis de la base, sans rien d'une autre tâche : la vague continue.
    assert!(!texte.contains("No other hand of this wave starts"), "{lieu} : {texte}");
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
        assert_eq!(vu.histoire, ["usage 1 m Estime", "fin 1 Rouge Constate", "refus 7023"]);
    }
    let ecrit = banc.ecrit();
    assert!(!ecrit.contains(&cle) && !ecrit.contains(MASQUEE), "{ecrit}");
}

#[test]
fn la_cle_dans_un_fichier_change_ou_dans_son_nom_refuse_la_tache() {
    let (banc, cle) = (Banc::neuf("cle-fichiers"), cle());
    let profil = banc.profil(&commande(), &cle);
    let binaire = [b"\xff\xfe\0", cle.as_bytes(), b"\0\xff"].concat();
    // Un gros fichier où la fin de la clé, celle qui se cherche, passe un mébioctet : un lecteur par morceaux ne la
    // coupe pas en deux.
    let gros = format!("{}{cle}\n", "x".repeat((1 << 20) + 8 - cle.len()));
    let nomme = |nom: &str| format!("the file {nom}, changed in its sandbox");
    let cas = [
        ("neuf.txt".to_string(), format!("K = \"{cle}\"\n").into_bytes(), nomme("neuf.txt")),
        ("suivi.txt".into(), format!("vieux\n{cle}\n").into_bytes(), nomme("suivi.txt")),
        ("sous/binaire.bin".into(), binaire, nomme("sous/binaire.bin")),
        ("gros.txt".into(), gros.into_bytes(), nomme("gros.txt")),
        ("journal.txt".into(), format!("HTTP 401, {MASQUEE}\n").into_bytes(), nomme("journal.txt")),
        (format!("{cle}.txt"), b"rien\n".to_vec(), NOM.into()),
        (format!("{cle}/f.txt"), b"rien\n".to_vec(), NOM.into()),
        // Ce qui est sous `.claude` ne se fige pas, mais son refus en dirait le nom.
        (format!(".claude/{cle}.txt"), b"rien\n".to_vec(), NOM.into()),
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
    let ecrit = banc.ecrit();
    assert!(!ecrit.contains(&cle) && !ecrit.contains(MASQUEE), "{ecrit}");
}

#[test]
fn un_nom_sous_claude_que_git_dit_encore_ou_accentue_se_cherche() {
    // Le refus 7006 dirait ces noms : ôté du disque mais gardé par l'index ou par un commit de la main ; et présent,
    // avec un signe hors de l'ASCII, que git peut rendre autrement qu'il n'est sur le disque.
    let cle = cle();
    let (seul, accent) = (format!(".claude/{cle}.md"), format!(".claude/é-{cle}.md"));
    let commiter: &[&str] = &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "x"];
    for (cas, nom, commite, ote) in
        [("index", &seul, false, true), ("commit", &seul, true, true), ("accent", &accent, false, false)]
    {
        let banc = Banc::neuf(&format!("cle-claude-{cas}"));
        ecrire(&banc.bac, nom, "rien\n");
        if ote {
            git(&banc.bac, &["add", "-f", nom]);
            if commite {
                git(&banc.bac, commiter);
                git(&banc.bac, &["rm", "-q", nom]);
                git(&banc.bac, commiter);
            } else {
                fs::remove_file(banc.bac.join(nom)).unwrap();
            }
        }
        refusee_pour_sa_cle(&banc.repondre(&banc.profil(&commande(), &cle), "fait"), NOM, &cle);
        assert!(!banc.ecrit().contains(&cle), "{cas}");
    }
}

#[test]
fn une_tache_dont_le_travail_porte_la_cle_n_entre_pas_dans_la_branche_de_la_vague() {
    let plan = Plan::lire("plan 1\nobjectif : o\npreuve : exit 0\n\ntache a\n    Écris.\n".as_bytes()).unwrap();
    for (contenu, entres) in [(cle(), 0), ("un travail honnête\n".to_string(), 1)] {
        let banc = Banc::neuf("cle-assemblage");
        // La preuve de la vague se joue sans le mur de cette sorte, qui n'est que sous Linux.
        let (profil, sans_mur) = (banc.profil(&commande(), &cle()), banc.profil("sorte = claude\n", ""));
        let id = lot();
        let mut vague = vague_d_une_copie(&id, &banc.depot, &banc.kraken, &profil, &plan, &banc.base);
        vague.assemblage =
            Some(assemblage::ouvrir(&banc.depot, &banc.kraken, &sans_mur, &id, &banc.base, "exit 0").unwrap());
        ecrire(&banc.bac, "neuf.txt", &contenu);
        vague.baux.ouvrir(1, Instant::now(), BAIL).unwrap();
        let (bac, depart, echeance) = (banc.bac.clone(), banc.base.clone(), instant(maintenant()));
        vague.taches[0] = Etat::Partie { bac, depart, echeance };
        let (envoi, _recu) = mpsc::channel();
        let rendu = (None, None, prise("fait"), None, Vec::new());
        thread::scope(|s| vague.recevoir(s, &envoi, banc.message(1, rendu)));
        let Etat::Finie(issue) = &vague.taches[0] else { panic!("une tâche finie") };
        assert_eq!(issue.is_ok(), entres == 1, "{issue:?}");
        let branche = format!("{}..{}", banc.base, vague.assemblage.as_ref().unwrap().branche());
        let changes = faire(geste(&banc.depot, &["log", "--format=", "--name-only", &branche])).unwrap();
        assert_eq!(changes.lines().filter(|ligne| *ligne == "neuf.txt").count(), entres, "{changes}");
    }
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
    refusee_pour_sa_cle(&lie_a(&cle), "the file lien, changed in its sandbox", &cle);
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
    let cas: [(&str, &[&str], &[&str]); 6] = [
        // Elle commence comme toutes celles de son fournisseur. Les blancs de ses bords n'en sont pas.
        (&format!(" {longue}\r\n"), &[&longue, MASQUEE], &["sk-or-v1", PREFIXE, "sk-or-v1...", "...wxyz"]),
        // Elle ne commence comme aucune autre : ses huit premiers signes seuls passent de même.
        ("leurre-sans-prefixe-abcd", &["leurre-sans-prefixe-abcd", "leurre-s...abcd"], &["leurre-s", "...abcd"]),
        // Treize signes : la plus courte que Hermes montre en partie. Douze : il n'en écrit rien, et elle ne se cherche
        // qu'entière.
        ("leurre-courte", &["leurre-courte", "leurre-c...urte"], &["leurre-c"]),
        ("leurre-court", &["leurre-court"], &["leurre-c...ourt", "***"]),
        // Plus courte, ce n'est pas une clé : un fournisseur qui n'en demande pas fait poser un mot de tous les jours.
        ("none", &[], &["display: none", "none"]),
        ("onze-signes", &[], &["onze-signes"]),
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
fn une_cle_que_lydite_coupe_en_deux_se_voit_encore() {
    // Lydite ne garde que la fin d'une sortie : la coupe tombe ici sur le premier signe de la clé.
    let (banc, cle) = (Banc::neuf("cle-coupee"), cle());
    let profil = banc.profil(&commande(), &cle);
    let sortie = queue(&format!("{cle}{}", "x".repeat(4000 + 1 - cle.len())));
    assert!(!sortie.contains(&cle) && sortie.contains(&cle[1..]), "{sortie}");
    refusee_pour_sa_cle(
        &banc.recevoir(&profil, (None, Some(sortie), prise("fait"), None, Vec::new())),
        "the output of its proof",
        &cle[1..],
    );
}

#[test]
fn aucune_coupe_de_lydite_ne_partage_une_ecriture_de_la_cle() {
    // La clé entière, ses seize derniers signes et sa forme masquée, dont l'une a des signes de plusieurs octets.
    let cle = "leurre-de-la-clé-du-fournisseur-é-1234";
    let bout: String = cle.chars().skip(cle.chars().count() - 16).collect();
    for ecriture in [cle, &bout, "leurre-d...1234"] {
        let n = ecriture.chars().count();
        // Autant de signes après elle qu'il en faut pour que `reste` des siens tombent dans les 4000 derniers.
        let texte = |reste: usize| format!("avant {ecriture}{}", "é".repeat(4000 - reste));
        for reste in 1..=n {
            let attendu = format!("{ecriture}{}", "é".repeat(4000 - reste));
            assert!(queue_sans_couper(&texte(reste), cle) == attendu, "{ecriture}, {reste}");
        }
        // Hors de la coupe, d'un côté ou de l'autre, ou sans clé, c'est `queue`.
        for texte in [texte(0), texte(n + 1), "court".into(), String::new()] {
            assert!(queue_sans_couper(&texte, cle) == queue(&texte), "{ecriture}");
        }
        assert!(queue_sans_couper(&texte(3), "") == queue(&texte(3)));
    }
    // En UTF-16, entière ou par sa fin : la coupe, sur le second de ses octets, recule au premier.
    let cle = "leurre-de-la-cle-du-fournisseur-1234";
    for octets in [u16::to_le_bytes, u16::to_be_bytes] {
        for ecriture in [cle, &cle[cle.len() - 16..]] {
            let large = String::from_utf8(ecriture.encode_utf16().flat_map(octets).collect()).unwrap();
            let texte = format!("avant {large}{}", "x".repeat(4001 - large.len()));
            let fin = queue_sans_couper(&texte, cle);
            assert!(fin.starts_with(&large) && fin.len() == 4001, "{ecriture}");
        }
    }
    // Deux copies qui se chevauchent : la coupe tombe dans les deux, puis dans la seconde seule.
    let (cle, deux) = ("ab-0123456789-ab", "ab-0123456789-ab-0123456789-ab");
    for (suite, debut) in [(3985, deux), (3990, cle)] {
        let texte = format!("{deux}{}", "x".repeat(suite));
        assert!(queue_sans_couper(&texte, cle) == format!("{debut}{}", "x".repeat(suite)), "{suite}");
    }
}

#[test]
fn le_masque_tient_la_place_de_chaque_ecriture_de_la_cle() {
    let cle = "leurre-de-la-clé-du-fournisseur-é-1234";
    let bout: String = cle.chars().skip(cle.chars().count() - 16).collect();
    for ecriture in [cle, &bout, "leurre-d...1234"] {
        assert_eq!(masquer(&format!("à {ecriture}é"), cle), "à [key]é");
        assert_eq!(masquer(&format!("{ecriture}{ecriture}"), &format!(" {cle}\n")), "[key][key]");
    }
    // En UTF-16, entière : pas seulement par sa fin.
    let ascii = "leurre-de-la-cle-du-fournisseur-1234";
    for octets in [u16::to_le_bytes, u16::to_be_bytes] {
        let large = String::from_utf8(ascii.encode_utf16().flat_map(octets).collect()).unwrap();
        assert_eq!(masquer(&format!("<{large}>"), ascii), "<[key]>");
    }
    // Citée par Rust ou par git, dans un nom de fichier : un guillemet, une barre inverse, un signe hors de l'ASCII.
    for (cle, citee) in [
        ("leurre-de-la-cle-du-fournisseur-12\"34", "leurre-de-la-cle-du-fournisseur-12\\\"34"),
        ("leurre-de-la-cle-du-fournisseur-12\\34", "leurre-de-la-cle-du-fournisseur-12\\\\34"),
        ("leurre-de-la-cle-du-fournisseur-é234", "leurre-de-la-cle-du-fournisseur-\\303\\251234"),
        ("leurre-de-la-clé-du-fournisseur-1\t234", "leurre-de-la-cl\\303\\251-du-fournisseur-1\\t234"),
    ] {
        assert_eq!(masquer(&format!("\"{citee}/f\" et \"{cle}\""), cle), "\"[key]/f\" et \"[key]\"", "{citee}");
        let bout: String = cle.chars().skip(cle.chars().count() - 16).collect();
        assert_eq!(masquer(&format!("<{bout:?}>"), cle), "<\"[key]\">", "{citee}");
    }
    // En minuscules, comme un client écrit l'hôte qu'il demande, même si sa fin seule n'a pas de majuscule ; et tenue
    // entière par la coupe.
    let mixte = "LEURRE-De-La-Cle-fournisseur-1234";
    let basse = mixte.to_lowercase();
    assert_eq!(masquer(&format!("<{mixte}> <{basse}>"), mixte), "<[key]> <[key]>");
    // Et sous toute autre casse, dans un nom de fichier.
    assert_eq!(masquer(&format!("<{}> <{mixte}>", mixte.to_uppercase()), &basse), "<[key]> <[key]>");
    let long = format!("{basse}{}", "y".repeat(3_990));
    assert_eq!(queue_sans_couper(&long, mixte), long);
    // Rust garde l'accent que git échappe.
    assert_eq!(masquer("<\"é-leurre-de-la-cle-12\\\"34\">", "é-leurre-de-la-cle-12\"34"), "<\"[key]\">");
    // Deux copies qui se chevauchent ne laissent rien de la seconde.
    assert_eq!(masquer("<ab-0123456789-ab-0123456789-ab>", "ab-0123456789-ab"), "<[key]>");
    // Une clé qui porte deux fois sa propre fin : la première finit au milieu de la clé, et ne démasque pas la suite.
    assert_eq!(masquer("<P0123456789abcdefQQQQ0123456789abcdef>", "P0123456789abcdefQQQQ0123456789abcdef"), "<[key]>");
    // Un mot posé pour un fournisseur qui ne demande pas de clé n'en est pas une : un texte honnête l'écrit.
    assert_eq!(masquer("none of them", "none"), "none of them");
    assert_eq!(masquer("rien", ""), "rien");
}

#[test]
fn le_blanc_qui_ouvre_la_fin_d_une_cle_peut_en_manquer() {
    // Les seize derniers signes de la première commencent par un blanc, ceux de la seconde par deux : ce qui ôte les
    // blancs autour d'un texte ôte aussi ceux-là.
    for cle in ["leurre-de-la-cle fournisseur-123", "leurre-de-la-cle\t\u{a0}ournisseur-123"] {
        let bout: String = cle.chars().skip(cle.chars().count() - 16).collect();
        for dit in [bout.as_str(), bout.trim(), cle] {
            assert!(porte_une_trace(format!("avant {dit} après").as_bytes(), &traces_de(cle)), "{dit:?}");
        }
        assert_eq!(masquer(bout.trim(), cle), "[key]");
        assert_eq!(masquer(cle, cle), "[key]");
        // Aucune coupe ne partage ce qui en reste.
        let texte = format!("{}{}", bout.trim(), "y".repeat(3990));
        assert_eq!(queue_sans_couper(&texte, cle), texte);
    }
    // De trop de blancs ne resterait qu'un bout qu'un travail honnête écrit : il ne se cherche pas seul.
    let trouee = "leurre-de-la-cle          123456";
    let porte = |texte: &str| porte_une_trace(texte.as_bytes(), &traces_de(trouee));
    assert!(porte(trouee) && !porte("123456"));
}

/// Git dit ce nom avec pertes, et rien ne s'ouvre à ce nom-là ; le gel, lui, prendrait le fichier.
#[cfg(target_os = "linux")]
#[test]
fn un_fichier_au_nom_hors_de_l_utf8_ne_passe_pas_pour_efface() {
    use std::os::unix::ffi::OsStrExt;
    let (banc, cle) = (Banc::neuf("cle-nom-brut"), cle());
    fs::write(banc.bac.join(std::ffi::OsStr::from_bytes(b"r\xffs.txt")), &cle).unwrap();
    let vu = banc.recevoir_de(2, &banc.profil(&commande(), &cle), (None, None, prise("fait"), None, Vec::new()));
    let erreur = vu.issue.unwrap_err();
    assert!(erreur.contains("which the hand changed, cannot be read") && !erreur.contains(&cle), "{erreur}");
    assert_eq!(vu.histoire, ["fin 2 Rouge Constate", "verdict Classee Constate"]);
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
    thread::scope(|s| vague.recevoir(s, &envoi, banc.message(1, rendu)));
    assert_eq!(banc.histoire("v"), ["périmée 1 Rouge Constate"]);
    assert!(!banc.ecrit().contains(&cle), "{}", banc.ecrit());
}

/// La clé que dit une preuve, dans le bac d'une tâche partie de la tête : la vague s'arrête, que le résultat soit pris
/// ou périmé, et même si l'API avait déjà refusé la clé d'une autre.
#[test]
fn la_cle_que_dit_la_preuve_d_une_tache_qui_en_suit_une_autre_condamne_la_vague() {
    let (banc, cle) = (Banc::neuf("cle-condamnee"), cle());
    let (profil, mut plan) = (banc.profil(&commande(), &cle), Plan::copies("objectif", None, 1));
    let rouge_mal_fini = Err(Echec::Erreur(format!("vérification rouge : {cle}")));
    let heures = || vec![(Jouee::Tache { main: 1, tentative: 1 }, crate::coeur::fil::Heures::de(0, Duration::ZERO))];
    let hote = CleVue { hote: true, dite: false };
    let demande = Constat { cle: hote, cle_par_preuve: hote, ..Constat::default() };
    let par_la_main = || Constat { cle: hote, ..Constat::default() };
    for (cas, de_la_tete, refusee_avant, perime, rendu, attendu) in [
        ("prise", true, false, false, (None, Some(cle.clone()), prise("fait"), None, heures()), true),
        ("périmée", true, false, true, (None, Some(cle.clone()), prise("fait"), None, heures()), true),
        ("périmée, dans son bac", true, false, true, (None, None, prise("fait"), None, heures()), true),
        ("après un 7025", true, true, false, (None, Some(cle.clone()), prise("fait"), None, heures()), true),
        ("correction", true, false, false, (None, Some(cle.clone()), prise("fait"), None, heures()), true),
        ("relance", true, false, false, (None, Some(cle.clone()), prise("fait"), None, heures()), true),
        ("dans son bac", true, false, false, (None, Some("vert".into()), prise("fait"), None, heures()), true),
        ("dans son bac, sans preuve", true, false, false, (None, None, prise("fait"), None, Vec::new()), false),
        ("indépendante, dans son bac", false, false, false, (None, None, prise("fait"), None, heures()), false),
        ("dans l'erreur d'une preuve", true, false, false, (None, None, rouge_mal_fini, None, heures()), true),
        // La mise en forme n'a pas d'heures : son constat le dit seul, même quand la main a demandé cet hôte aussi.
        (
            "un hôte, par la mise en forme",
            true,
            false,
            false,
            (Some(demande), None, prise("fait"), None, Vec::new()),
            true,
        ),
        ("dans la réponse", true, false, false, (None, None, prise(&cle), None, Vec::new()), false),
        // Une preuve a tourné : ce que la main a dit aussi ne dit pas que ses fichiers ne la portent pas.
        ("dans la réponse et dans son bac", true, false, false, (None, None, prise(&cle), None, heures()), true),
        (
            "un hôte et dans son bac",
            true,
            false,
            false,
            (Some(par_la_main()), None, prise("fait"), None, heures()),
            true,
        ),
        ("un hôte", true, false, false, (Some(par_la_main()), None, prise("fait"), None, Vec::new()), false),
        ("indépendante", false, false, false, (None, Some(cle.clone()), prise("fait"), None, heures()), false),
    ] {
        // D'une correction ou de la relance d'une CI, la tâche ne dépend d'aucune, et part quand même d'une tête.
        let corrige = ["correction", "relance"].contains(&cas);
        let _ = fs::remove_file(banc.bac.join("neuf.txt"));
        if cas.contains("dans son bac") {
            ecrire(&banc.bac, "neuf.txt", &cle);
        }
        plan.taches[0].depend = if de_la_tete && !corrige { vec!["avant".into()] } else { Vec::new() };
        let id = lot();
        let mut vague = vague_d_une_copie(&id, &banc.depot, &banc.kraken, &profil, &plan, &banc.base);
        (vague.corrige, vague.role) = (corrige, if cas == "relance" { Role::Relance } else { Role::Main });
        let bail = if perime { Duration::ZERO } else { BAIL };
        vague.baux.ouvrir(1, Instant::now(), bail).unwrap();
        vague.taches[0] = if perime {
            assert_eq!(vague.baux.expirer(Instant::now() + Duration::from_secs(1)), [(1, 1)]);
            Etat::Finie(Err("refused (7004): trop tard".into()))
        } else {
            Etat::Partie { bac: banc.bac.clone(), depart: banc.base.clone(), echeance: instant(maintenant()) }
        };
        if refusee_avant {
            let refus = vague.refus_de_la_cle(1);
            vague.cle_refusee.get_or_init(|| refus);
        }
        let (envoi, _recu) = mpsc::channel();
        thread::scope(|s| vague.recevoir(s, &envoi, banc.message(1, rendu)));
        assert_eq!(vague.cle_dite.as_ref().map(|refus| refus.code), attendu.then_some(Code::CleTrouvee), "{cas}");
        assert_eq!(vague.retenue(), attendu, "{cas}");
        // Une autre tâche, retenue, l'est pour la clé dite : la 7025 conseillerait de garder ce qui est fusionné.
        if attendu {
            vague.taches[0] = Etat::Attente;
            vague.retenir(1, None);
            let Etat::Finie(Err(texte)) = &vague.taches[0] else { panic!("{cas} : une tâche retenue") };
            assert!(texte.starts_with("refused (7023)"), "{cas} : {texte}");
            // Une relance suit une tête déjà poussée : sa PR peut en porter un morceau.
            assert_eq!(texte.contains("nothing of it is pushed"), cas != "relance", "{cas} : {texte}");
            assert_eq!(texte.contains("already pushed, and its pull request"), cas == "relance", "{cas} : {texte}");
        }
    }
    assert!(!banc.ecrit().contains(&cle), "{}", banc.ecrit());
}

/// Le refus que la vague garde pour la forge et la relecture, qui le notent et le disent, ne montre pas plus la clé que
/// celui de la tâche : un nom de fichier la porte en minuscules, où la recherche ne la voit pas, et l'id de la tâche.
#[test]
fn le_refus_garde_d_une_cle_dite_ne_la_montre_pas() {
    let (banc, cle) = (Banc::neuf("cle-gardee"), "Leurre-De-La-Cle-Du-Fournisseur-1234");
    let (profil, mut plan) = (banc.profil(&commande(), cle), Plan::copies("objectif", None, 1));
    (plan.taches[0].id, plan.taches[0].depend) = (cle.into(), vec!["avant".into()]);
    let (nom, heures) = (cle.to_lowercase(), crate::coeur::fil::Heures::de(0, Duration::ZERO));
    ecrire(&banc.bac, &format!("{nom}.txt"), cle);
    let mut vague = vague_d_une_copie("v", &banc.depot, &banc.kraken, &profil, &plan, &banc.base);
    vague.baux.ouvrir(1, Instant::now(), BAIL).unwrap();
    vague.taches[0] =
        Etat::Partie { bac: banc.bac.clone(), depart: banc.base.clone(), echeance: instant(maintenant()) };
    let (envoi, _recu) = mpsc::channel();
    let rendu = (None, None, prise("fait"), None, vec![(Jouee::Tache { main: 1, tentative: 1 }, heures)]);
    thread::scope(|s| vague.recevoir(s, &envoi, banc.message(1, rendu)));
    for garde in [vague.cle_dite.as_ref(), vague.cle_refusee.get()] {
        let refus = garde.expect("une preuve a tourné dans ce bac : la clé est à révoquer");
        assert_eq!(refus.code, Code::CleTrouvee, "{refus}");
        assert!(refus.preuve.contains("([key]) : the provider's key"), "{refus}");
        assert!(refus.preuve.contains("is in the file [key].txt, changed in its sandbox"), "{refus}");
        assert!(!refus.to_string().to_lowercase().contains(&nom), "{refus}");
    }
    // Ni la fin de la main, que le fil garde, ni l'issue de sa tâche.
    let Etat::Finie(Err(issue)) = &vague.taches[0] else { panic!("une tâche refusée") };
    assert!(issue.contains("[key].txt") && !issue.to_lowercase().contains(&nom), "{issue}");
    assert!(banc.ecrit().contains("[key].txt") && !banc.ecrit().to_lowercase().contains(&nom), "{}", banc.ecrit());
}

/// Un fil qui ne s'écrit plus arrête la vague (7012) ; la clé qu'une preuve a dite la condamne quand même.
#[test]
fn la_cle_dite_condamne_la_vague_meme_quand_le_fil_ne_s_ecrit_plus() {
    let (banc, cle) = (Banc::neuf("cle-sans-fil"), cle());
    let (profil, mut plan) = (banc.profil(&commande(), &cle), Plan::copies("objectif", None, 1));
    plan.taches[0].depend = vec!["avant".into()];
    let mut vague = vague_d_une_copie("v", &banc.depot, &banc.kraken, &profil, &plan, &banc.base);
    vague.baux.ouvrir(1, Instant::now(), BAIL).unwrap();
    vague.taches[0] =
        Etat::Partie { bac: banc.bac.clone(), depart: banc.base.clone(), echeance: instant(maintenant()) };
    let fichier = banc.kraken.join(crate::branchements::dossier::FICHIER);
    let _ = fs::remove_file(&fichier);
    fs::create_dir_all(&fichier).unwrap();
    let (envoi, _recu) = mpsc::channel();
    let rendu = (None, Some(cle.clone()), prise("fait"), None, Vec::new());
    thread::scope(|s| vague.recevoir(s, &envoi, banc.message(1, rendu)));
    let Etat::Finie(Err(issue)) = &vague.taches[0] else { panic!("une tâche finie") };
    assert!(issue.contains("7012") && !issue.contains(&cle), "{issue}");
    assert_eq!(vague.cle_dite.map(|refus| refus.code), Some(Code::CleTrouvee));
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
    let liens = Liens { preparation: Some(&preparer), sans_essai: true, ..Liens::default() };
    let plan = Plan::copies("objectif", None, 2);
    let menee = lancer_avec(&banc.depot, &banc.kraken, &profil, &plan, BAIL, &banc.base, liens).unwrap();
    refusee(&menee.issues[0].0, &menee.issues[0].1, 7023);
    assert!(
        menee.issues[1]
            .1
            .as_ref()
            .is_err_and(|erreur| erreur.starts_with("hand: its key is not read, or its conductor is not accepted"))
    );
    let evenements = fil(&banc.kraken);
    assert_eq!(histoire_de(&evenements, 1), ["bail 1", "début 1", "fin 1 Rouge Constate", "refus 7023"]);
    assert_eq!(histoire_de(&evenements, 2).last().map(String::as_str), Some("verdict Classee Constate"));
}

/// Une clé plus longue que 64 octets, comme en donnent plusieurs fournisseurs.
fn longue() -> String {
    format!("{PREFIXE}{}-wxyz", "leurre".repeat(20))
}

#[test]
fn une_cle_qui_n_est_pas_de_l_ascii_se_cherche_entiere_et_masquee() {
    let banc = Banc::neuf("cle-signes");
    let cle = "abcdefgé-leurre-à-€-fin";
    let profil = banc.profil(&commande(), cle);
    for texte in [cle, "abcdefgé...-fin"] {
        refusee(texte, &banc.repondre(&profil, &format!("<{texte}>")).issue, 7023);
    }
}

#[test]
fn chaque_trace_se_voit_a_chaque_place_autour_du_bord_d_un_morceau() {
    // Chacune seule : une plus longue que les autres a besoin d'un recouvrement à sa taille.
    for trace in traces_de(&longue()) {
        for avant in [0, 1, trace.len() / 2, trace.len() - 1, trace.len()] {
            let texte = [vec![b'x'; (1 << 20) - avant], trace.clone(), vec![b'y'; 3]].concat();
            let vue = flux_porte_une_trace(&texte[..], &traces_de(&longue())).unwrap();
            assert!(vue, "{avant} octets de {trace:?} avant le bord");
        }
    }
}

#[test]
fn la_cle_au_bout_d_un_fichier_plus_lourd_que_la_borne_des_epingles_se_voit() {
    use std::io::{Seek, SeekFrom};
    let (banc, cle) = (Banc::neuf("cle-lourd"), cle());
    let mut lourd = fs::File::create(banc.bac.join("lourd.bin")).unwrap();
    lourd.seek(SeekFrom::Start(BORNE_EMPREINTE + 1)).unwrap();
    lourd.write_all(cle.as_bytes()).unwrap();
    drop(lourd);
    let vu = banc.repondre(&banc.profil(&commande(), &cle), "fait");
    refusee_pour_sa_cle(&vu, "the file lourd.bin, changed in its sandbox", &cle);
}

#[test]
fn chaque_fichier_change_se_cherche_et_chaque_nom_dans_ses_deux_formes() {
    let (banc, cle) = (Banc::neuf("cle-plusieurs"), cle());
    let profil = banc.profil(&commande(), &cle);
    ecrire(&banc.bac, "a.txt", "propre\n");
    ecrire(&banc.bac, "b.txt", &cle);
    refusee_pour_sa_cle(&banc.repondre(&profil, "fait"), "the file b.txt, changed in its sandbox", &cle);
    fs::remove_file(banc.bac.join("b.txt")).unwrap();
    ecrire(&banc.bac, &format!("dump_{MASQUEE}.json"), "propre\n");
    refusee_pour_sa_cle(&banc.repondre(&profil, "fait"), NOM, &cle);
}

/// Un fichier du bac que Lydite n'ouvre pas, tant que ce qui est rendu vit.
#[cfg(windows)]
fn illisible(chemin: &Path) -> fs::File {
    use std::os::windows::fs::OpenOptionsExt;
    fs::write(chemin, "x\n").unwrap();
    fs::OpenOptions::new().read(true).share_mode(0).open(chemin).unwrap()
}

#[cfg(unix)]
fn illisible(chemin: &Path) -> &Path {
    use std::os::unix::fs::PermissionsExt;
    fs::write(chemin, "x\n").unwrap();
    fs::set_permissions(chemin, fs::Permissions::from_mode(0o000)).unwrap();
    chemin
}

#[test]
fn un_fichier_illisible_rougit_une_prise_sans_rouge_d_abord_et_laisse_un_autre_verdict() {
    let (banc, cle) = (Banc::neuf("cle-illisible"), cle());
    let profil = banc.profil(&commande(), &cle);
    let tenu = banc.bac.join("tenu.txt");
    let _illisible = illisible(&tenu);
    let rouge = Evenement::Rouge {
        vague: "v".into(),
        main: 1,
        tentative: 1,
        base: banc.base.clone(),
        fichiers: vec![format!("t.txt {}", "0".repeat(64))],
        verif: "rouge".into(),
    };
    let vu = banc.recevoir(&profil, (None, None, prise("fait"), Some(rouge), Vec::new()));
    assert!(vu.issue.is_err(), "{:?}", vu.issue);
    assert_eq!(vu.histoire[0], "fin 1 Rouge Constate");
    assert!(!banc.ecrit().contains("main.rouge"), "le rouge d'abord d'une tentative rouge ne se note pas");
    assert!(banc.ecrit().contains("the file tenu.txt, which the hand changed, cannot be read"));
    let au_plafond = banc.recevoir(&profil, (None, None, Err(Echec::Plafond("cher".into())), None, Vec::new()));
    refusee(&au_plafond.main, &au_plafond.issue, 7019);
    let impossible = banc.recevoir(&profil, (None, None, Err(Echec::Impossible("non".into())), None, Vec::new()));
    assert_eq!(impossible.histoire, ["fin 1 Rouge Declare", "verdict Impossible Declare"]);
}

#[test]
fn la_cle_dans_le_bac_refuse_la_tache_quel_que_soit_le_verdict() {
    let (banc, cle) = (Banc::neuf("cle-verdicts"), cle());
    let profil = banc.profil(&commande(), &cle);
    ecrire(&banc.bac, "neuf.txt", &cle);
    let dit = || "sans elle".to_string();
    for echec in [
        Echec::Impossible(dit()),
        Echec::Contredite(dit()),
        Echec::Coupure(529, dit()),
        Echec::Tuee(dit()),
        Echec::Plafond(dit()),
    ] {
        let vu = banc.recevoir(&profil, (None, None, Err(echec), None, Vec::new()));
        refusee_pour_sa_cle(&vu, "the file neuf.txt, changed in its sandbox", &cle);
    }
}

#[test]
fn la_main_d_un_juge_est_cherchee_comme_une_autre() {
    let (banc, cle) = (Banc::neuf("cle-juge"), cle());
    let (profil, plan) = (banc.profil(&commande(), &cle), Plan::copies("relire", None, 1));
    let id = lot();
    let mut vague = vague_d_une_copie(&id, &banc.depot, &banc.kraken, &profil, &plan, &banc.base);
    let juge = |_: &Path| Ok(());
    vague.juge = Some(&juge);
    let main = vague.main(1);
    // Le diff que Lydite lui a posé la porte aussi : ce n'est pas lui que le refus nomme.
    ecrire(&banc.bac, DIFF, &format!("-K = {cle}\n"));
    ecrire(&banc.bac, "REMARQUES.lydite", &format!("remarques 2\n\nremarque 1\n    {cle}\n"));
    vague.baux.ouvrir(1, Instant::now(), BAIL).unwrap();
    let (bac, depart, echeance) = (banc.bac.clone(), banc.base.clone(), instant(maintenant()));
    vague.taches[0] = Etat::Partie { bac, depart, echeance };
    let (envoi, _recu) = mpsc::channel();
    let rendu = (None, None, prise("PREUVE: vert"), None, Vec::new());
    thread::scope(|s| vague.recevoir(s, &envoi, banc.message(1, rendu)));
    let Etat::Finie(issue) = &vague.taches[0] else { panic!("une tâche finie") };
    assert!(refusee(&main, issue, 7023).contains("the file REMARQUES.lydite"), "{issue:?}");
}

/// Lydite pose au relecteur le diff de la vague, où une clé qu'on ôte du dépôt se lit encore.
#[test]
fn le_diff_que_lydite_pose_au_relecteur_ne_l_accuse_pas() {
    let (banc, cle) = (Banc::neuf("cle-diff"), cle());
    let traces = traces_de(&cle);
    ecrire(&banc.bac, DIFF, &format!("-K = {cle}\n"));
    ecrire(&banc.bac, FICHIER_PREUVE, &cle);
    let cherche = |poses: &[&str]| trace_dans_le_bac(&banc.bac, &banc.base, &[], poses, &traces).unwrap();
    assert_eq!(cherche(&[DIFF, FICHIER_PREUVE]), None);
    // Une main qui n'est pas un juge n'a rien reçu de tel : ce qui porte ce nom est à elle.
    assert_eq!(cherche(&[]), Some("the file DIFF.lydite, changed in its sandbox".to_string()));
}

#[test]
fn la_cle_trouvee_le_compte_lu_et_les_heures_restent_et_le_refus_dit_que_le_bac_peut_la_garder() {
    use crate::coeur::protocole::{Jetons, Usage};
    let (banc, cle) = (Banc::neuf("cle-nombres"), cle());
    let jetons = Jetons { entree: 3_000, sortie: 1_500, ..Jetons::default() };
    let constat = Constat { usage: Usage { jetons, ..Usage::default() }, compte: true, ..Constat::default() };
    let heures = Heures { debut: instant(0), fin: instant(1) };
    let preuves = vec![(Jouee::Tache { main: 1, tentative: 1 }, heures)];
    let vu = banc.recevoir(&banc.profil(&commande(), &cle), (Some(constat), None, prise(&cle), None, preuves));
    let texte = refusee(&vu.main, &vu.issue, 7023);
    assert!(texte.contains("Its sandbox stays on this machine and may hold the key"), "{texte}");
    let comptees: Vec<_> = fil(&banc.kraken)
        .into_iter()
        .filter_map(|e| match e {
            Evenement::Usage { entree, sortie, micro_dollars, .. } => Some((entree, sortie, micro_dollars)),
            _ => None,
        })
        .collect();
    assert_eq!(comptees, [(3_000, 1_500, 6_000)]);
    assert!(banc.ecrit().contains("vague.preuve"), "les heures de la preuve se notent");
}
#[test]
fn la_cle_se_voit_en_utf_16_que_git_garderait_en_clair() {
    // Le fichier n'est que la clé, et elle a seize signes : aucun octet voisin ne fait passer une forme pour l'autre.
    let (banc, cle) = (Banc::neuf("cle-seize"), "leurre-de-seize!");
    let profil = banc.profil(&commande(), cle);
    let boutistes: [fn(u16) -> [u8; 2]; 2] = [u16::to_le_bytes, u16::to_be_bytes];
    for octets in boutistes {
        fs::write(banc.bac.join("neuf.strings"), cle.encode_utf16().flat_map(octets).collect::<Vec<u8>>()).unwrap();
        refusee_pour_sa_cle(&banc.repondre(&profil, "fait"), "the file neuf.strings, changed in its sandbox", cle);
    }
}

#[test]
fn oter_la_cle_du_depot_est_un_travail_honnete() {
    // La base porte ici la clé dans un fichier et dans un nom de fichier.
    let (mut banc, cle) = (Banc::neuf("cle-otee"), cle());
    let profil = banc.profil(&commande(), &cle);
    let nomme = format!("{cle}.txt");
    ecrire(&banc.bac, &nomme, "rien\n");
    git(&banc.bac, &["add", "-A"]);
    git(&banc.bac, &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "avec"]);
    banc.base = faire(geste(&banc.bac, &["rev-parse", "HEAD"])).unwrap().trim().into();
    fs::remove_file(banc.bac.join(&nomme)).unwrap();
    ecrire(&banc.bac, "intact.txt", "ôtée\n");
    assert_eq!(banc.repondre(&profil, "fait").issue.map(|pris| pris.sortie), Ok("fait".to_string()));
}

/// Le refus 7025 que la vague retient pour ses autres mains, après ce message d'une main dont l'API a refusé la clé, et
/// ce qu'elle a fait de sa tâche.
fn refusee_par_l_api(banc: &Banc, profil: &Profil, role: Role, erreur: &str) -> (Vu, Refus) {
    refusee_par_l_api_de("1", banc, profil, role, erreur)
}

/// [`refusee_par_l_api`], dont la tâche a cet id.
fn refusee_par_l_api_de(tache: &str, banc: &Banc, profil: &Profil, role: Role, erreur: &str) -> (Vu, Refus) {
    let (id, mut plan) = (lot(), Plan::copies("objectif", None, 1));
    plan.taches[0].id = tache.into();
    let mut vague = vague_d_une_copie(&id, &banc.depot, &banc.kraken, profil, &plan, &banc.base);
    vague.role = role;
    vague.baux.ouvrir(1, Instant::now(), BAIL).unwrap();
    let (bac, depart, echeance) = (banc.bac.clone(), banc.base.clone(), instant(maintenant()));
    vague.taches[0] = Etat::Partie { bac, depart, echeance };
    let jetons = crate::coeur::protocole::Jetons { entree: 3_000, ..Default::default() };
    let usage = Usage { jetons, ..Usage::default() };
    let constat = Constat { usage, compte: true, cle_refusee: true, ..Constat::default() };
    let rendu = (Some(constat), None, Err(Echec::CleRefusee(erreur.into())), None, Vec::new());
    let (envoi, _recu) = mpsc::channel();
    thread::scope(|s| vague.recevoir(s, &envoi, banc.message(1, rendu)));
    assert!(vague.retenue(), "plus aucune main ne part");
    let Etat::Finie(issue) = mem::replace(&mut vague.taches[0], Etat::Attente) else { panic!("une tâche finie") };
    let refus = vague.cle_refusee.get().unwrap().clone();
    (Vu { main: vague.main(1), issue, histoire: banc.histoire(&id) }, refus)
}

/// Le 7025 que la vague garde part à la forge et à la relecture, qui le notent et le disent : il ne montre pas la clé
/// non plus, que l'id de la tâche porte ici, que l'erreur de la main la redise ou non.
#[test]
fn le_refus_garde_d_une_cle_refusee_par_l_api_ne_la_montre_pas() {
    let (banc, cle) = (Banc::neuf("cle-refusee-gardee"), cle());
    let profil = banc.profil(&commande(), &cle);
    for erreur in ["API Error: 401", cle.as_str()] {
        let (vu, refus) = refusee_par_l_api_de(&cle, &banc, &profil, Role::Main, erreur);
        assert_eq!(refus.code, Code::CleRefusee, "{refus}");
        assert!(refus.preuve.contains("([key]): the provider refuses the key"), "{refus}");
        assert!(!refus.to_string().contains(&cle) && !vu.issue.unwrap_err().contains(&cle), "{refus}");
    }
    assert!(!banc.ecrit().contains(&cle), "{}", banc.ecrit());
}

#[test]
fn une_cle_refusee_par_l_api_retient_les_autres_mains_que_son_erreur_la_redise_ou_non() {
    let (banc, cle) = (Banc::neuf("cle-refusee"), cle());
    let profil = banc.profil(&commande(), &cle);
    // Redite, la clé est d'abord à révoquer (7023) ; dans les deux cas, la main est comptée, et la vague sait que l'API
    // refuse sa clé.
    let redite = format!("API Error: 401 {MASQUEE}");
    for (erreur, code) in [("API Error: 401", 7025), (redite.as_str(), 7023), (cle.as_str(), 7023)] {
        let (vu, refus) = refusee_par_l_api(&banc, &profil, Role::Main, erreur);
        let texte = refusee(&vu.main, &vu.issue, code);
        assert!(texte.contains("CLE_ESSAI"), "{texte}");
        assert_eq!(vu.histoire, ["usage 1 m Estime", "fin 1 Rouge Constate", &format!("refus {code}")], "{erreur}");
        assert_eq!(refus.code, Code::CleRefusee, "{refus}");
        assert!(refus.preuve.contains("the environment variable CLE_ESSAI holds"), "{refus}");
        assert!(!refus.to_string().contains("wxyz") && !texte.contains("wxyz"), "{refus} {texte}");
    }
    // Une main qui relit ou corrige vient après un travail qui n'est pas bon à prendre tel quel ; de même la relance de
    // la CI.
    for (role, prendre) in [
        (Role::Main, true),
        (Role::Decoupeur, true),
        (Role::Relecteur, false),
        (Role::Correction, false),
        (Role::Relance, false),
    ] {
        let conseil = refusee_par_l_api(&banc, &profil, role, "API Error: 401").1.correction;
        assert!(conseil.contains("put a key that the provider accepts in CLE_ESSAI"), "{role:?} : {conseil}");
        assert_eq!(conseil.contains("bring them into your base"), prendre, "{role:?} : {conseil}");
        assert_eq!(conseil.contains("do not take that work as it is"), !prendre, "{role:?} : {conseil}");
    }
    let ecrit = banc.ecrit();
    assert!(!ecrit.contains(&cle) && !ecrit.contains(MASQUEE), "{ecrit}");
}

#[test]
fn un_changement_cache_a_git_n_echappe_pas_a_la_recherche_et_ne_l_arrete_pas() {
    // La clé est dans le fichier caché, puis dans un fichier que git voit, à côté d'un autre qui est caché.
    let cle = cle();
    for marque in ["--assume-unchanged", "--skip-worktree"] {
        for (porte, autre) in [("suivi.txt", "neuf.txt"), ("neuf.txt", "suivi.txt")] {
            let banc = Banc::neuf("cle-cachee");
            git(&banc.bac, &["update-index", marque, "suivi.txt"]);
            ecrire(&banc.bac, porte, &cle);
            ecrire(&banc.bac, autre, "autre\n");
            let vu = banc.repondre(&banc.profil(&commande(), &cle), "fait");
            refusee_pour_sa_cle(&vu, &format!("the file {porte}, changed in its sandbox"), &cle);
            assert!(!banc.ecrit().contains(&cle), "{marque}, {porte}");
        }
    }
}

#[test]
fn un_refus_masque_aussi_la_sortie_de_sa_preuve() {
    let banc = Banc::neuf("cle-verif");
    let cle = "leurre-de-la-cle-du-fournisseur-12\"34";
    let (profil, plan, id) = (banc.profil(&commande(), cle), Plan::copies("objectif", None, 1), lot());
    let mut vague = vague_d_une_copie(&id, &banc.depot, &banc.kraken, &profil, &plan, &banc.base);
    // Git cite ce nom échappé, et une preuve l'affiche : la recherche ne le voit pas.
    vague.refuser(1, Refus::new(Code::PreuveRouge, "rouge", "relance"), Some(format!("?? {cle:?}")));
    let verif = fil(&banc.kraken).into_iter().find_map(|evenement| match evenement {
        Evenement::Refus { verif, .. } => verif,
        _ => None,
    });
    assert_eq!(verif.as_deref(), Some("?? \"[key]\""));
}
