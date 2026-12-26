//! Les heures des preuves au fil (`vague.preuve`) : une ligne par preuve jouée, à sa place, et des heures qui encadrent
//! son jeu et lui seul. Les preuves de ces essais notent elles-mêmes, hors des bacs, le dossier où elles jouent.

use super::*;

/// Les preuves que le fil du dossier de Kraken note, dans son ordre.
fn preuves(kraken: &Path) -> Vec<PreuveVague> {
    let (_, lues) = lire_avec_lancements(kraken).unwrap();
    let preuve = |lu| if let LancementLu::Preuve(preuve) = lu { Some(preuve) } else { None };
    lues.into_iter().filter_map(preuve).collect()
}

/// Le nom du dossier où joue cette preuve de la vague `v`. `rang` : combien de fois la même preuve s'est déjà notée
/// avant elle. Le rouge d'abord se rejoue une fois avec tous les fichiers (rang 0), puis une fois par ligne `red` s'il
/// y en a plusieurs : le nom du bac de la ligne de rang `n` porte `n`.
fn lieu(v: &str, jouee: Jouee, rang: usize) -> String {
    match jouee {
        Jouee::Base | Jouee::Fusion { .. } => format!("vague-{v}"),
        Jouee::Tache { main, .. } => format!("main-{v}-{main}"),
        Jouee::RougeDAbord { main, tentative } if rang == 0 => format!("main-{v}-{main}-rouge-{tentative}"),
        Jouee::RougeDAbord { main, tentative } => format!("main-{v}-{main}-rouge-{tentative}-{rang}"),
    }
}

/// Écrit dans `racine` un script `sh` ou, sous Windows, `cmd`, et rend la ligne de commande qui le joue.
fn script_du_systeme(racine: &Path, nom: &str, sh: &str, cmd: &str) -> String {
    if cfg!(windows) {
        let chemin = racine.join(format!("{nom}.cmd"));
        fs::write(&chemin, format!("@echo off\n{cmd}\n").replace('\n', "\r\n")).unwrap();
        chemin.display().to_string()
    } else {
        let chemin = racine.join(format!("{nom}.sh"));
        fs::write(&chemin, format!("{sh}\n")).unwrap();
        format!("sh {}", chemin.display())
    }
}

/// Ce qui finit une preuve : des lignes de `sh`, et les mêmes de `cmd`.
type Fin = (String, String);

fn verte() -> Fin {
    ("exit 0".into(), "exit /b 0".into())
}

/// Rouge tant que `fichier` manque.
fn exige(fichier: &str) -> Fin {
    (format!("[ -f {fichier} ]"), format!("if not exist {fichier} exit /b 1\nexit /b 0"))
}

/// Rouge dès que `fichier` est là.
fn refuse(fichier: &str) -> Fin {
    (format!("[ ! -f {fichier} ]"), format!("if exist {fichier} exit /b 1\nexit /b 0"))
}

/// Une preuve qui écrit au bout de `<racine>/jeux` le nom du dossier où elle joue, puis finit ainsi.
fn preuve_notee(racine: &Path, nom: &str, (sh, cmd): Fin) -> String {
    let jeux = racine.join("jeux");
    let sh = format!("basename \"$PWD\" >> '{}'\n{sh}", jeux.display());
    let cmd = format!("for %%I in (.) do >>\"{}\" echo %%~nxI\n{cmd}", jeux.display());
    script_du_systeme(racine, nom, &sh, &cmd)
}

/// Une fausse main qui écrit ces fichiers dans son bac et finit sur `PREUVE: vert`.
fn main_qui_pose(racine: &Path, fichiers: &[&str]) -> Vec<String> {
    let sh: String = fichiers.iter().map(|fichier| format!("echo x > {fichier}\n")).collect();
    let cmd: String = fichiers.iter().map(|fichier| format!("echo x> {fichier}\n")).collect();
    let commande = script_du_systeme(
        racine,
        "main",
        &format!("cat > /dev/null\n{sh}echo 'PREUVE: vert'"),
        &format!("findstr \"^\" > nul\n{cmd}echo PREUVE: vert"),
    );
    commande.split(' ').map(String::from).collect()
}

/// Mène ce plan et rend l'issue de ses tâches, l'id de la vague et ses preuves notées : chaque jeu de la preuve a sa
/// ligne, dans l'ordre, et aucune ligne n'est de trop. Le plan est en série : deux mains à la fois joueraient leurs
/// preuves dans un ordre, et rendraient leurs messages dans un autre.
fn une_ligne_par_jeu(racine: &Path, main: Vec<String>, plan: &Plan) -> (Issues, String, Vec<Jouee>) {
    let (depot, kraken) = (depot(racine), racine.join("lydite"));
    let (_, issues) = lancer(&depot, &kraken, &Profil::faux(main, DELAI), plan, BAIL).unwrap();
    let v = vague_du_fil(&kraken);
    let notees = preuves(&kraken);
    assert!(notees.iter().all(|preuve| preuve.vague == v), "{notees:?}");
    let jouees: Vec<Jouee> = notees.iter().map(|preuve| preuve.jouee).collect();
    let jeux = fs::read_to_string(racine.join("jeux")).unwrap_or_default();
    let jeux: Vec<&str> = jeux.lines().map(str::trim).collect();
    let rang = |place: usize| jouees[..place].iter().filter(|avant| **avant == jouees[place]).count();
    let lieux: Vec<String> = jouees.iter().enumerate().map(|(place, jouee)| lieu(&v, *jouee, rang(place))).collect();
    assert_eq!(lieux, jeux, "une ligne par jeu, dans l'ordre : {jouees:?}");
    (issues, v, jouees)
}

/// Les types des lignes de la vague qui entourent chacune de ses `vague.preuve`, dans l'ordre, sans compter les autres
/// `vague.preuve` ; `rien` au bout du fil.
fn voisines(racine: &Path, v: &str) -> Vec<[String; 2]> {
    let genres = genres_de(&racine.join("lydite"), v);
    let est_une_preuve = |genre: &String| genre == "vague.preuve";
    let dit = |genre: Option<&String>| genre.map_or("rien", String::as_str).to_string();
    let autour = |rang: usize| {
        let avant = genres[..rang].iter().rev().find(|genre| !est_une_preuve(genre));
        let apres = genres[rang..].iter().find(|genre| !est_une_preuve(genre));
        [dit(avant), dit(apres)]
    };
    (0..genres.len()).filter(|&rang| est_une_preuve(&genres[rang])).map(autour).collect()
}

fn tache(main: usize, tentative: usize) -> Jouee {
    Jouee::Tache { main, tentative }
}

fn rouge(main: usize, tentative: usize) -> Jouee {
    Jouee::RougeDAbord { main, tentative }
}

#[test]
fn la_base_chaque_tentative_et_chaque_fusion_ont_leur_ligne_apres_celle_qui_dit_leur_issue() {
    let racine = racine("preuves-plan");
    // La preuve de `b` rougit la première fois dans un bac, et y laisse `marque` : la relance la fait passer.
    let une_fois = (
        "if [ -f marque ]; then exit 0; fi\n: > marque\nexit 1".to_string(),
        "if exist marque exit /b 0\ntype nul > marque\nexit /b 1".to_string(),
    );
    let de_b = format!("preuve : {}", preuve_notee(&racine, "de-b", une_fois));
    let plan = plan(&[
        "plan 1",
        "objectif : Deux tâches en série",
        &format!("preuve : {}", preuve_notee(&racine, "de-la-vague", verte())),
        "tache a",
        "    Écrire a",
        "tache b",
        "depend : a",
        &de_b,
        "    Écrire b",
    ]);
    let (issues, v, jouees) = une_ligne_par_jeu(&racine, main_de_vague(&racine), &plan);
    for (id, issue) in &issues {
        assemblee(id, issue);
    }
    let fusion = |main| Jouee::Fusion { main };
    // La fusion de `b` rejoue deux preuves : celle de la vague, puis la preuve propre de `b`, une ligne chacune.
    assert_eq!(jouees, [Jouee::Base, tache(1, 1), fusion(1), tache(2, 1), tache(2, 2), fusion(2), fusion(2)]);
    let attendues = [
        ["vague.fiche", "vague.lancement"],
        ["main.fin", "main.verdict"],
        ["vague.fusion", "main.bail"],
        ["main.fin", "main.bail"],
        ["main.fin", "main.verdict"],
        ["vague.fusion", "rien"],
        ["vague.fusion", "rien"],
    ];
    assert_eq!(voisines(&racine, &v), attendues);
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn une_preuve_rouge_apres_la_fusion_a_sa_ligne_apres_le_refus() {
    let racine = racine("preuves-7008");
    let plan = plan(&[
        "plan 1",
        "objectif : Rougir la vague",
        &format!("preuve : {}", preuve_notee(&racine, "de-la-vague", refuse("commun.txt"))),
        "tache a",
        &format!("preuve : {}", preuve_notee(&racine, "de-a", verte())),
        "    Écrire commun.txt",
    ]);
    let (issues, v, jouees) = une_ligne_par_jeu(&racine, main_qui_pose(&racine, &["commun.txt"]), &plan);
    refusee(&issues[0].0, &issues[0].1, 7008);
    assert_eq!(jouees, [Jouee::Base, tache(1, 1), Jouee::Fusion { main: 1 }]);
    assert_eq!(voisines(&racine, &v)[2], ["vague.refus", "rien"]);
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn le_rouge_d_abord_a_sa_ligne_qu_il_rougisse_ou_non_et_aucune_s_il_n_a_pas_joue() {
    // `vert` : la preuve ne demande que le test, elle passe donc sur la base plus lui, et la tentative rougit.
    let cas = [
        (
            "rouge",
            "red : test.txt",
            "fix.txt",
            vec![tache(1, 1), rouge(1, 1), Jouee::Fusion { main: 1 }, Jouee::Fusion { main: 1 }],
        ),
        ("vert", "red : test.txt", "test.txt", vec![tache(1, 1), rouge(1, 1), tache(1, 2), rouge(1, 2)]),
        ("sans-jeu", "red : declared", "fix.txt", vec![tache(1, 1), tache(1, 2)]),
    ];
    for (nom, red, demande, suite) in cas {
        let racine = racine(&format!("preuves-rouge-{nom}"));
        let plan = plan(&[
            "plan 1",
            "objectif : Le test d'abord",
            &format!("preuve : {}", preuve_notee(&racine, "de-la-vague", verte())),
            "tache a",
            &format!("preuve : {}", preuve_notee(&racine, "de-a", exige(demande))),
            red,
            "    Écrire le test et le correctif",
        ]);
        let (issues, v, jouees) = une_ligne_par_jeu(&racine, main_qui_pose(&racine, &["test.txt", "fix.txt"]), &plan);
        assert_eq!(issues[0].1.is_ok(), nom == "rouge", "{nom} : {issues:?}");
        assert_eq!(jouees, [vec![Jouee::Base], suite].concat(), "{nom}");
        // Le rouge constaté se note avec la fin de la tentative : les heures viennent après les deux.
        let avant = if nom == "rouge" { "main.rouge" } else { "main.fin" };
        assert_eq!(voisines(&racine, &v)[1][0], avant, "{nom}");
        let _ = fs::remove_dir_all(&racine);
    }
}

#[test]
fn deux_lignes_red_ont_trois_lignes_d_heures_une_par_rejeu_chacune_dans_son_bac() {
    let racine = racine("preuves-rouge-deux-lignes");
    let plan = plan(&[
        "plan 1",
        "objectif : Deux essais d'abord",
        &format!("preuve : {}", preuve_notee(&racine, "de-la-vague", verte())),
        "tache a",
        &format!("preuve : {}", preuve_notee(&racine, "de-a", exige("fix.txt"))),
        "red : test.txt",
        "red : test-2.txt",
        "    Écrire les deux tests et le correctif",
    ]);
    let main = main_qui_pose(&racine, &["test.txt", "test-2.txt", "fix.txt"]);
    let (issues, v, jouees) = une_ligne_par_jeu(&racine, main, &plan);
    assemblee(&issues[0].0, &issues[0].1);
    // Le rejeu de tous les fichiers, puis celui de chaque ligne seule : trois lignes, dans trois bacs, que
    // `une_ligne_par_jeu` a comparés un à un, chacun à son heure (le nom du dernier porte son rang).
    let fusion = Jouee::Fusion { main: 1 };
    assert_eq!(jouees, [Jouee::Base, tache(1, 1), rouge(1, 1), rouge(1, 1), rouge(1, 1), fusion, fusion]);
    let bacs: Vec<String> = fs::read_to_string(racine.join("jeux")).unwrap().lines().map(|b| b.trim().into()).collect();
    let bac = format!("main-{v}-1");
    let les_trois = [format!("{bac}-rouge-1"), format!("{bac}-rouge-1-1"), format!("{bac}-rouge-1-2")];
    assert_eq!(bacs[2..5], les_trois);
    // Les trois suivent le `main.rouge`, qui note le constat une fois.
    let avant: Vec<String> = voisines(&racine, &v)[2..5].iter().map(|[avant, _]| avant.clone()).collect();
    assert_eq!(avant, ["main.rouge"; 3]);
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn des_copies_ont_les_heures_de_leur_verification_et_ce_qui_ne_joue_aucune_preuve_n_en_a_pas() {
    let racine = racine("preuves-copies");
    let verifier = preuve_notee(&racine, "copie", verte());
    let plan = Plan::copies("objectif", Some(&verifier), 1);
    let (_, v, jouees) = une_ligne_par_jeu(&racine, main_qui_pose(&racine, &["a.txt"]), &plan);
    assert_eq!(jouees, [tache(1, 1)]);
    assert_eq!(voisines(&racine, &v), [["main.fin", "main.verdict"]]);
    // Sans vérification, sous un juge, qui lit lui-même ce que la main laisse, ou quand la main échoue : aucune ligne.
    let juge = |_: &Path| -> Result<(), String> { Ok(()) };
    let absente = Profil::faux(vec!["lydite-main-introuvable".into()], DELAI);
    let verte = Profil::faux(main_qui_pose(&racine, &["a.txt"]), DELAI);
    let sans_verifier = Plan::copies("objectif", None, 1);
    let cas = [
        ("sans vérification", &verte, &sans_verifier, None),
        ("un juge", &verte, &plan, Some(&juge as Juge<'_>)),
        ("une main qui ne part pas", &absente, &plan, None),
    ];
    let (depot, kraken) = (racine.join("depot"), racine.join("lydite"));
    let base = git(&depot, &["rev-parse", "HEAD"]);
    for (nom, profil, plan, juge) in cas {
        let menee =
            lancer_avec(&depot, &kraken, profil, plan, BAIL, &base, Liens { juge, ..Liens::default() }).unwrap();
        let siennes = preuves(&kraken).into_iter().filter(|preuve| preuve.vague == menee.id).count();
        assert_eq!(siennes, 0, "{nom}");
    }
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn une_base_rouge_ne_laisse_aucune_ligne_et_celle_d_un_decoupeur_va_a_sa_vague() {
    let racine = racine("preuves-base");
    let (depot, kraken) = (depot(&racine), racine.join("lydite"));
    let base = git(&depot, &["rev-parse", "HEAD"]);
    let profil = Profil::faux(main_qui_pose(&racine, &["a.txt"]), DELAI);
    let toujours = preuve_notee(&racine, "rouge", exige("absent.txt"));
    let rouge = plan(&["plan 1", "objectif : o", &format!("preuve : {toujours}"), "tache a", "    Écrire a"]);
    let refus = lancer(&depot, &kraken, &profil, &rouge, BAIL).unwrap_err();
    assert_eq!(refus.code, Code::BaseRouge);
    assert!(!kraken.join("fil.jsonl").exists(), "une base rouge n'ouvre pas de vague, et n'écrit rien au fil");
    // Une vague qui n'éprouve pas la base elle-même note les heures qu'on lui donne, juste avant son lancement.
    let heures = Heures::de(1_000, Duration::from_secs(1));
    let juge = |_: &Path| -> Result<(), String> { Ok(()) };
    let liens = Liens { juge: Some(&juge), epreuve: Some(&heures), ..Liens::default() };
    let copies = Plan::copies("Découper", Some("exit 0"), 1);
    let menee = lancer_avec(&depot, &kraken, &profil, &copies, BAIL, &base, liens).unwrap();
    assert_eq!(preuves(&kraken), [PreuveVague { vague: menee.id.clone(), jouee: Jouee::Base, heures }]);
    assert_eq!(voisines(&racine, &menee.id), [["vague.ouverte", "vague.lancement"]]);
    let _ = fs::remove_dir_all(&racine);
}

/// Un script que la main, la mise en forme et les preuves d'un essai jouent pas à pas : à son appel `n`, compté d'un
/// appel à l'autre, il écrit dans `<racine>/pas-<n>.ici` le nom du dossier où il joue, puis attend
/// `<racine>/pas-<n>.libre`, deux minutes au plus. Libéré, il finit selon son mot : `main` pose `test.txt` et `fix.txt`
/// et finit sur `PREUVE: vert`, `tache` rougit sans `fix.txt`, un autre mot est vert. Un seul appel court à la fois.
/// Rend la commande, sans son mot.
fn pas_a_pas(racine: &Path) -> String {
    let d = racine.display();
    let sh = format!(
        "d='{d}'\n\
         [ \"$1\" = main ] && cat > /dev/null\n\
         n=1\n\
         while [ -f \"$d/pas-$n.ici\" ]; do n=$((n + 1)); done\n\
         basename \"$PWD\" > \"$d/pas.tmp\"\n\
         mv \"$d/pas.tmp\" \"$d/pas-$n.ici\"\n\
         t=0\n\
         while [ ! -f \"$d/pas-$n.libre\" ]; do\n\
         t=$((t + 1))\n\
         [ \"$t\" -ge 1200 ] && exit 1\n\
         sleep 0.1\n\
         done\n\
         case \"$1\" in\n\
         main) echo test > test.txt; echo fix > fix.txt; echo 'PREUVE: vert' ;;\n\
         tache) [ -f fix.txt ] || exit 1 ;;\n\
         esac"
    );
    let cmd = format!(
        "set \"d={d}\"\n\
         if \"%1\"==\"main\" findstr \"^\" > nul\n\
         set n=1\n\
         :compter\n\
         if not exist \"%d%\\pas-%n%.ici\" goto ecrire\n\
         set /a n+=1\n\
         goto compter\n\
         :ecrire\n\
         for %%I in (.) do >\"%d%\\pas.tmp\" echo %%~nxI\n\
         move /y \"%d%\\pas.tmp\" \"%d%\\pas-%n%.ici\" > nul\n\
         set t=0\n\
         :attendre\n\
         if exist \"%d%\\pas-%n%.libre\" goto libre\n\
         set /a t+=1\n\
         if %t% geq 115 exit /b 1\n\
         ping -n 2 127.0.0.1 > nul\n\
         goto attendre\n\
         :libre\n\
         if \"%1\"==\"main\" (echo test>test.txt& echo fix>fix.txt& echo PREUVE: vert)\n\
         if \"%1\"==\"tache\" if not exist fix.txt exit /b 1\n\
         exit /b 0"
    );
    script_du_systeme(racine, "pas", &sh, &cmd)
}

#[test]
fn les_heures_d_une_preuve_encadrent_son_jeu_sans_la_main_la_mise_en_forme_ni_la_preuve_d_avant() {
    let racine = racine("preuves-heures");
    let (depot, kraken) = (depot(&racine), racine.join("lydite"));
    let pas = pas_a_pas(&racine);
    let main = format!("{pas} main").split(' ').map(String::from).collect();
    let profil = Profil::faux(main, Duration::from_secs(150));
    let plan = plan(&[
        "plan 1",
        "objectif : Un pas après l'autre",
        &format!("preuve : {pas} vague"),
        &format!("forme : {pas} forme"),
        "tache a",
        &format!("preuve : {pas} tache"),
        "red : test.txt",
        "    Écrire le test et le correctif",
    ]);
    // Sept pas, un à la fois : la base, la main, la mise en forme, la preuve de la tâche, le rouge d'abord, la fusion,
    // puis la preuve propre de la tâche entrée, rejouée sur la tête de la vague. L'essai lit l'heure pendant que chacun
    // l'attend : elle tombe dans ce pas, quelle que soit la charge. Il le laisse encore durer un peu : le début et la
    // durée se coupent chacun à la milliseconde.
    let mut vus: Vec<(String, String)> = Vec::new();
    let (_, issues) = pendant_la_vague(&depot, &kraken, &profil, &plan, |vague| {
        for n in 1..=7 {
            let ici = racine.join(format!("pas-{n}.ici"));
            attendre(&format!("le pas {n}"), vague, || ici.is_file());
            vus.push((fs::read_to_string(&ici).unwrap().trim().to_string(), instant(maintenant())));
            thread::sleep(Duration::from_millis(20));
            fs::write(racine.join(format!("pas-{n}.libre")), "").unwrap();
        }
    });
    assemblee(&issues[0].0, &issues[0].1);
    assert!(!racine.join("pas-8.ici").exists(), "sept pas, et pas un de plus");
    let (v, notees) = (vague_du_fil(&kraken), preuves(&kraken));
    let lieux: Vec<&str> = vus.iter().map(|(ou, _)| ou.as_str()).collect();
    let (vague, bac) = (format!("vague-{v}"), format!("main-{v}-1"));
    assert_eq!(lieux, [&vague, &bac, &bac, &bac, &format!("{bac}-rouge-1"), &vague, &vague]);
    // Chaque preuve et son pas : l'heure lue pendant lui est dedans, celles des pas d'avant et d'après sont dehors.
    let fusion = Jouee::Fusion { main: 1 };
    let attendues: [(Jouee, usize); 5] =
        [(Jouee::Base, 0), (tache(1, 1), 3), (rouge(1, 1), 4), (fusion, 5), (fusion, 6)];
    assert_eq!(notees.iter().map(|preuve| preuve.jouee).collect::<Vec<_>>(), attendues.map(|(jouee, _)| jouee));
    for (PreuveVague { jouee, heures: Heures { debut, fin }, .. }, (_, pas)) in notees.iter().zip(attendues) {
        let vu = |pas: usize| vus.get(pas).map(|(_, vu)| vu);
        let (avant, apres) = (pas.checked_sub(1).and_then(vu), vu(pas + 1));
        assert!(vu(pas).is_some_and(|vu| debut <= vu && vu <= fin), "{jouee:?}, de {debut} à {fin} : {vus:?}");
        assert!(avant.is_none_or(|vu| vu <= debut), "{jouee:?} commence à {debut}, avant la fin d'un autre : {vus:?}");
        assert!(apres.is_none_or(|vu| fin <= vu), "{jouee:?} finit à {fin}, après le début d'un autre : {vus:?}");
    }
    let gel = notes(&kraken).into_iter().find(|note| matches!(note.evenement, Evenement::Gel { .. })).unwrap();
    assert!(gel.instant <= notees[3].heures.debut, "le gel n'est pas dans l'heure de la preuve d'après la fusion");
    // Les lignes d'aujourd'hui dans leur ordre, et chaque `vague.preuve` après celle qui dit son issue.
    let attendus = [
        "vague.ouverte",
        "vague.assemblage",
        "vague.tache",
        "vague.fiche",
        "vague.preuve",
        "vague.lancement",
        "main.bail",
        "main.debut",
        "main.consigne",
        "main.fin",
        "main.rouge",
        "vague.preuve",
        "vague.preuve",
        "main.verdict",
        "main.gel",
        "vague.fusion",
        "vague.preuve",
        "vague.preuve",
    ];
    assert_eq!(genres_de(&kraken, &v), attendus);
    let _ = fs::remove_dir_all(&racine);
}
