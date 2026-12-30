//! `lydite status --json`, joué sur le binaire lui-même : chaque essai écrit un fil à la main dans un dossier de Lydite
//! jetable, et lit l'objet comme un programme le lirait. Ce que l'objet promet est dans `docs/status-json.md`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write;
use std::ops::Index;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};

// ----- Un lecteur de JSON strict, juste assez large pour l'objet -----

#[derive(Debug, Clone, PartialEq)]
enum Json {
    Nul,
    Booleen(bool),
    Entier(u64),
    Texte(String),
    Liste(Vec<Json>),
    Objet(BTreeMap<String, Json>),
}

impl Json {
    /// Le document entier : rien ne suit la valeur que sa fin de ligne.
    fn lire(texte: &str) -> Json {
        let mut reste = texte;
        let valeur = Json::valeur(&mut reste);
        assert_eq!(reste, "\n", "un objet, une fin de ligne, et rien d'autre");
        valeur
    }

    fn valeur(reste: &mut &str) -> Json {
        for (mot, valeur) in [("null", Json::Nul), ("true", Json::Booleen(true)), ("false", Json::Booleen(false))] {
            if let Some(suite) = reste.strip_prefix(mot) {
                *reste = suite;
                return valeur;
            }
        }
        match reste.chars().next() {
            Some('"') => Json::Texte(Json::chaine(reste)),
            Some('[') => {
                let mut liste = Vec::new();
                Json::membres(reste, ']', |reste| liste.push(Json::valeur(reste)));
                Json::Liste(liste)
            }
            Some('{') => {
                let mut objet = BTreeMap::new();
                Json::membres(reste, '}', |reste| {
                    let cle = Json::chaine(reste);
                    *reste = reste.strip_prefix(':').expect("un deux-points après la clé");
                    let valeur = Json::valeur(reste);
                    assert!(objet.insert(cle.clone(), valeur).is_none(), "la clé {cle} est redite");
                });
                Json::Objet(objet)
            }
            _ => {
                let fin = reste.find(|c: char| !c.is_ascii_digit()).unwrap_or(reste.len());
                let nombre = reste[..fin].parse().unwrap_or_else(|_| panic!("une valeur, pas {:.40}", *reste));
                *reste = &reste[fin..];
                Json::Entier(nombre)
            }
        }
    }

    /// Les membres d'une liste ou d'un objet, séparés par des virgules, jusqu'à `fin`.
    fn membres(reste: &mut &str, fin: char, mut lire: impl FnMut(&mut &str)) {
        *reste = &reste[1..];
        if let Some(suite) = reste.strip_prefix(fin) {
            *reste = suite;
            return;
        }
        loop {
            lire(reste);
            if let Some(suite) = reste.strip_prefix(fin) {
                *reste = suite;
                return;
            }
            *reste = reste.strip_prefix(',').expect("une virgule entre deux membres");
        }
    }

    fn chaine(reste: &mut &str) -> String {
        assert!(reste.starts_with('"'), "un guillemet ouvre un texte, pas {:.40}", *reste);
        let mut texte = String::new();
        let mut suite = reste.char_indices().skip(1);
        while let Some((i, c)) = suite.next() {
            match c {
                '"' => {
                    *reste = &reste[i + 1..];
                    return texte;
                }
                '\\' => match suite.next().unwrap().1 {
                    'n' => texte.push('\n'),
                    'r' => texte.push('\r'),
                    't' => texte.push('\t'),
                    'b' => texte.push('\u{8}'),
                    'f' => texte.push('\u{c}'),
                    'u' => {
                        let code: String = suite.by_ref().take(4).map(|(_, c)| c).collect();
                        texte.push(char::from_u32(u32::from_str_radix(&code, 16).unwrap()).unwrap());
                    }
                    c @ ('"' | '\\' | '/') => texte.push(c),
                    c => panic!("\\{c} n'est pas un échappement"),
                },
                c => {
                    assert!(c >= ' ', "un contrôle brut dans un texte : {c:?}");
                    texte.push(c);
                }
            }
        }
        panic!("une chaîne sans fin")
    }

    fn liste(&self) -> &[Json] {
        let Json::Liste(liste) = self else { panic!("une liste, pas {self:?}") };
        liste
    }

    fn mot(&self) -> &str {
        let Json::Texte(texte) = self else { panic!("un texte, pas {self:?}") };
        texte
    }

    fn cles(&self) -> BTreeSet<&str> {
        let Json::Objet(objet) = self else { panic!("un objet, pas {self:?}") };
        objet.keys().map(String::as_str).collect()
    }
}

impl Index<&str> for Json {
    type Output = Json;

    fn index(&self, cle: &str) -> &Json {
        let Json::Objet(objet) = self else { panic!("un objet, pas {self:?}") };
        objet.get(cle).unwrap_or_else(|| panic!("la clé {cle} manque : {:?}", objet.keys()))
    }
}

impl Index<usize> for Json {
    type Output = Json;

    fn index(&self, rang: usize) -> &Json {
        &self.liste()[rang]
    }
}

fn texte(valeur: &str) -> Json {
    Json::Texte(valeur.into())
}

fn textes(valeurs: &[&str]) -> Json {
    Json::Liste(valeurs.iter().map(|valeur| texte(valeur)).collect())
}

// ----- Un fil écrit à la main -----

/// L'instant de la ligne `rang` d'un fil, comptée depuis 1 : une ligne par seconde.
fn instant(rang: usize) -> String {
    format!("2026-10-31T21:{:02}:{:02}.000Z", rang / 60, rang % 60)
}

/// Un dossier de Lydite neuf, et ses lignes : chaque note prend le `seq` et la seconde qui suivent.
struct Fil {
    dossier: PathBuf,
    lignes: Vec<String>,
}

impl Fil {
    fn neuf(nom: &str) -> Fil {
        let dossier = std::env::temp_dir().join(format!("lydite-json-{nom}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dossier);
        fs::create_dir(&dossier).unwrap();
        Fil { dossier, lignes: Vec::new() }
    }

    /// Note `corps`, les champs de ce type après la `vague`, à la fin du fil.
    fn noter(&mut self, genre: &str, vague: &str, corps: &str) -> &mut Fil {
        let n = self.lignes.len() + 1;
        let origine = match (genre, corps.contains(r#""foi":"declare""#)) {
            ("main.fin", true) => format!("agent:main-{vague}-{}", corps.split([':', ',']).nth(1).unwrap()),
            _ => "humain".into(),
        };
        let suite = if corps.is_empty() { String::new() } else { format!(",{corps}") };
        self.lignes.push(format!(
            concat!(
                r#"{{"v":2,"seance":"s","seq":{n},"instant":"{instant}","#,
                r#""origine":"{origine}","origine_foi":"declare","type":"{genre}","vague":"{vague}"{suite}}}"#
            ),
            n = n,
            instant = instant(n),
            origine = origine,
            genre = genre,
            vague = vague,
            suite = suite
        ));
        let mut fichier =
            fs::OpenOptions::new().create(true).append(true).open(self.dossier.join("fil.jsonl")).unwrap();
        fichier.write_all(format!("{}\n", self.lignes[n - 1]).as_bytes()).unwrap();
        self
    }

    /// L'instant de la première note de la vague.
    fn ouverture(&self, vague: &str) -> String {
        let sienne = format!(r#""vague":"{vague}""#);
        instant(1 + self.lignes.iter().position(|ligne| ligne.contains(&sienne)).unwrap())
    }

    /// Réécrit le fil entier, après un changement de ses lignes.
    fn ecrire(&self) {
        let texte: String = self.lignes.iter().map(|ligne| format!("{ligne}\n")).collect();
        fs::write(self.dossier.join("fil.jsonl"), texte).unwrap();
    }

    /// L'ouverture d'une vague à plan : ses tâches, sans fiche, puis son lancement.
    fn a_plan(&mut self, vague: &str, taches: &[(&str, &str)]) -> &mut Fil {
        self.noter(
            "vague.ouverte",
            vague,
            &format!(r#""n":{},"depot":"/srv/depot","verifier":null,"objectif":"Deux fichiers""#, taches.len()),
        );
        self.noter(
            "vague.assemblage",
            vague,
            &format!(r#""branche":"lydite/vague-{vague}","base":"{SHA}","preuve":"cargo test""#),
        );
        for (rang, (id, depend)) in (1..).zip(taches) {
            let corps = format!(
                concat!(
                    r#""main":{rang},"id":"{id}","depend":"{depend}","preuve":"cargo test","#,
                    r#""objectif":"\nTâche {id}\nLa suite""#
                ),
                rang = rang,
                id = id,
                depend = depend
            );
            self.noter("vague.tache", vague, &corps);
        }
        self
    }

    /// Une vague de copies d'une main, à sa preuve.
    fn copie(&mut self, vague: &str) -> &mut Fil {
        self.noter("vague.ouverte", vague, r#""n":1,"depot":"/srv/depot","verifier":"make","objectif":"o""#)
    }

    fn lancement(&mut self, vague: &str, plan: Option<&str>) -> &mut Fil {
        let plan = plan.map_or("null".into(), |plan| format!(r#""{plan}""#));
        self.noter("vague.lancement", vague, &format!(r#""version":"0.5.2","plan":{plan}"#))
    }

    fn fin(&mut self, vague: &str, code: u8) -> &mut Fil {
        self.noter("vague.fin", vague, &format!(r#""code":{code}"#))
    }

    /// Le départ d'une tentative, dont le bail finit à `echeance`.
    fn depart(&mut self, vague: &str, main: usize, tentative: usize, modele: &str, echeance: &str) -> &mut Fil {
        let qui = format!(r#""main":{main},"tentative":{tentative}"#);
        self.noter("main.bail", vague, &format!(r#"{qui},"echeance":"{echeance}""#));
        self.noter("main.debut", vague, &qui);
        self.noter(
            "main.lancement",
            vague,
            &format!(
                concat!(
                    r#"{qui},"profil":"essai","empreinte":"{HACHE}","modele":"{modele}","effort":"high","#,
                    r#""mur":"exige","reglages":"{{}}","reglages_depot":"","foi":"declare""#
                ),
                qui = qui,
                HACHE = HACHE,
                modele = modele
            ),
        )
    }

    fn usage(&mut self, vague: &str, main: usize, tentative: usize, micro_dollars: u64, base: &str) -> &mut Fil {
        let corps = format!(
            concat!(
                r#""main":{},"tentative":{},"modele":"m","entree":1,"sortie":1,"cache_ecrit":0,"cache_lu":0,"#,
                r#""reflexion":0,"micro_dollars":{},"base":"{}","foi":"declare""#
            ),
            main, tentative, micro_dollars, base
        );
        self.noter("main.usage", vague, &corps)
    }

    /// Le `main.duree` d'une tentative ; `duree_ms` et `tours` sont écrits tels quels, `null` compris.
    fn duree(&mut self, vague: &str, main: usize, tentative: usize, duree_ms: &str, tours: &str) -> &mut Fil {
        let corps =
            format!(r#""main":{main},"tentative":{tentative},"duree_ms":{duree_ms},"tours":{tours},"foi":"declare""#);
        self.noter("main.duree", vague, &corps)
    }

    /// La fin d'une tentative : `texte` est écrit tel quel entre guillemets.
    fn finie(&mut self, vague: &str, main: usize, tentative: usize, couleur: &str, foi: &str, texte: &str) -> &mut Fil {
        let corps = format!(
            concat!(r#""main":{},"tentative":{},"couleur":"{}","foi":"{}","#, r#""texte":"{}","verif":null"#),
            main, tentative, couleur, foi, texte
        );
        self.noter("main.fin", vague, &corps)
    }

    fn verdict(&mut self, vague: &str, main: usize, verdict: &str, foi: &str) -> &mut Fil {
        self.noter("main.verdict", vague, &format!(r#""main":{main},"verdict":"{verdict}","foi":"{foi}""#))
    }

    fn fusion(&mut self, vague: &str, main: usize) -> &mut Fil {
        self.noter("vague.fusion", vague, &format!(r#""main":{main},"sha":"{SHA}","verif":"ok","foi":"constate""#))
    }

    /// Les heures d'une preuve rejouée ; `main` et `tentative` sont écrits tels quels, `null` compris.
    fn preuve(
        &mut self,
        vague: &str,
        sorte: &str,
        (main, tentative): (&str, &str),
        [debut, fin]: [&str; 2],
    ) -> &mut Fil {
        let corps = format!(
            concat!(r#""sorte":"{}","main":{},"tentative":{},"#, r#""debut":"{}","fin":"{}""#),
            sorte, main, tentative, debut, fin
        );
        self.noter("vague.preuve", vague, &corps)
    }

    /// Le même fil sans ses `vague.preuve`, tel qu'un Lydite d'avant elles l'aurait écrit : mêmes instants, des `seq`
    /// qui se suivent.
    fn sans_les_preuves(&self, nom: &str) -> Fil {
        let mut sans = Fil::neuf(nom);
        let gardees = self.lignes.iter().filter(|ligne| !ligne.contains(r#""type":"vague.preuve""#));
        for (n, ligne) in (1..).zip(gardees) {
            let (avant, apres) = ligne.split_once(r#""seq":"#).unwrap();
            sans.lignes.push(format!(r#"{avant}"seq":{n},{}"#, apres.split_once(',').unwrap().1));
        }
        assert!(sans.lignes.len() < self.lignes.len(), "le fil a des `vague.preuve`");
        sans.ecrire();
        sans
    }

    /// Le verrou du dossier, tenu comme par un lancement qui court : il se lâche quand le fichier se ferme.
    fn tenu(&self) -> fs::File {
        let fichier = fs::File::create(self.dossier.join("lancer.verrou")).unwrap();
        fichier.lock().unwrap();
        fichier
    }

    /// Lâche le verrou, et n'en rend la main qu'une fois le dossier libre : un processus qu'un autre essai lance garde
    /// un instant une copie du fichier, et le verrou avec elle. L'attente est bornée à 30 s.
    fn lacher(&self, tenu: fs::File) {
        drop(tenu);
        let debut = Instant::now();
        while fs::File::open(self.dossier.join("lancer.verrou")).unwrap().try_lock_shared().is_err() {
            assert!(debut.elapsed() < Duration::from_secs(30), "le verrou ne se lâche pas");
            thread::sleep(Duration::from_millis(1));
        }
    }

    /// `lydite <args>` sur ce dossier ; le dossier personnel de l'humain n'est jamais lu.
    fn commande(&self, args: &[&str]) -> Command {
        let leurre = self.dossier.join("personnel");
        let mut commande = Command::new(env!("CARGO_BIN_EXE_lydite"));
        commande.args(args).env("LYDITE_DOSSIER", &self.dossier).env("USERPROFILE", &leurre).env("HOME", leurre);
        commande
    }

    fn lydite(&self, args: &[&str]) -> Output {
        self.commande(args).output().unwrap()
    }

    /// L'objet que `status --json` écrit, son code, et sa sortie d'erreur.
    fn objet(&self) -> (Json, i32, String) {
        let sortie = self.lydite(&["status", "--json"]);
        let dit = String::from_utf8(sortie.stdout).unwrap();
        (Json::lire(&dit), sortie.status.code().unwrap(), String::from_utf8(sortie.stderr).unwrap())
    }
}

impl Drop for Fil {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dossier);
    }
}

const SHA: &str = "9f2c41a7d3b85e60c1a49d27b8e3f5a60d1c2b34";
const HACHE: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
/// Une échéance qui ne passe pas pendant l'essai, et une passée depuis longtemps.
const LOIN: &str = "2999-01-01T00:00:00.000Z";
const PASSEE: &str = "2026-10-31T00:00:00.000Z";

/// Des vagues d'un même lancement : même processus, un tirage qui croît.
const V: &str = "1000_7_0";
const R: &str = "1100_7_4";

/// Un lancement fini : la vague d'un plan de deux tâches, `a`, critique, assemblée, et `b`, que rien ne borne, refusée
/// après sa relance ; sa relecture ; sa PR et sa CI ; sa fin. Chaque preuve que Lydite y rejoue a ses heures.
fn lancement_fini(nom: &str) -> Fil {
    let mut fil = Fil::neuf(nom);
    fil.a_plan(V, &[("a", ""), ("b", "a")]);
    let fiche = format!(
        concat!(
            r#""main":1,"modele":"haiku","relance":"sonnet","effort":"low","effort_relance":null,"#,
            // Deux lignes `red` à deux fichiers, dont un commun : `red_files` les liste tous, dans l'ordre, une fois.
            r#""fichiers":"src/a.rs\ntests/","critique":true,"rouge":"tests/a.rs src/a.rs\ntests/b.rs src/a.rs","#,
            r#""empreintes":"un nom.md {}","proteges":".agents/skills/","foi":"declare""#
        ),
        HACHE
    );
    fil.noter("vague.fiche", V, &fiche);
    let fiche = concat!(
        r#""main":2,"modele":"sonnet","relance":"opus","effort":null,"effort_relance":"high","fichiers":null,"#,
        r#""critique":false,"rouge":null,"empreintes":"","proteges":".agents/skills/","foi":"declare""#
    );
    fil.noter("vague.fiche", V, fiche);
    fil.preuve(V, "base", ("null", "null"), ["2026-10-31T20:50:00Z", "2026-10-31T20:52:30.5Z"]);
    fil.lancement(V, Some(HACHE));
    fil.depart(V, 1, 1, "haiku", LOIN);
    fil.noter("main.fournisseur", V, r#""main":1,"tentative":1,"fournisseur":"api.exemple.test","foi":"declare""#);
    fil.noter("main.constat", V, r#""main":1,"tentative":1,"version":"2.1.317","mur_actif":true,"foi":"constate""#);
    fil.usage(V, 1, 1, 700, "estime").duree(V, 1, 1, "93400", "12").finie(V, 1, 1, "vert", "constate", "fait");
    let rouge = format!(r#""main":1,"tentative":1,"base":"{SHA}","fichiers":"tests/a.rs {HACHE}","verif":"FAILED""#);
    fil.noter("main.rouge", V, &rouge);
    fil.preuve(V, "tache", ("1", "1"), ["2026-10-31T21:00:12.001Z", "2026-10-31T21:00:12.002Z"]);
    fil.preuve(V, "rouge_dabord", ("1", "1"), ["2026-10-31T21:00:12.003Z", "2026-10-31T21:00:12.004Z"]);
    fil.verdict(V, 1, "prise", "constate").fusion(V, 1);
    fil.preuve(V, "fusion", ("1", "null"), ["2026-10-31T21:00:15.005Z", "2026-10-31T21:00:15.006Z"]);
    fil.depart(V, 2, 1, "sonnet", LOIN).usage(V, 2, 1, 40, "forfait");
    fil.finie(V, 2, 1, "rouge", "constate", "7013 vague.hors_fichiers : règle\\nchemin en trop");
    // Un début fabriqué, d'avant celui de la ligne d'avant : la liste doit suivre le fil, non les débuts.
    fil.preuve(V, "tache", ("2", "1"), ["2026-10-31T21:00:14.007Z", "2026-10-31T21:00:14.008Z"]);
    fil.depart(V, 2, 2, "opus", LOIN).usage(V, 2, 2, 9, "inconnu").usage(V, 2, 2, 5, "estime");
    fil.finie(V, 2, 2, "vert", "constate", "fait");
    fil.preuve(V, "tache", ("2", "2"), ["2026-10-31T21:00:25.009Z", "2026-10-31T21:00:25.010Z"]);
    fil.verdict(V, 2, "prise", "constate");
    fil.noter(
        "vague.refus",
        V,
        r#""main":2,"code":7008,"regle":"La règle","preuve":"vu\nici","correction":"Corrige","verif":"FAILED""#,
    );
    fil.preuve(V, "fusion", ("2", "null"), ["2026-10-31T21:00:30.011Z", "2026-10-31T21:00:30.012Z"]);
    fil.copie(R).noter("vague.relecteur", R, &format!(r#""relue":"{V}""#)).lancement(R, None);
    fil.depart(R, 1, 1, "opus", LOIN).usage(R, 1, 1, 300, "forfait");
    fil.finie(R, 1, 1, "vert", "constate", "relu").verdict(R, 1, "prise", "constate");
    fil.noter("vague.relecture", R, &format!(r#""relue":"{V}","n":3,"bloquantes":0,"remarques":"remarques 2""#));
    let pr = format!(
        r#""branche":"b","base":"main","sha":"{SHA}","numero":12,"url":"https://exemple.test/12","foi":"constate""#
    );
    fil.noter("forge.pr", V, &pr);
    fil.noter("forge.ci", V, &format!(r#""numero":12,"sha":"{SHA}","couleur":"vert","texte":"ci","foi":"constate""#));
    fil.fin(R, 1);
    fil
}

// ----- Les essais -----

#[test]
fn une_vague_finie_se_dit_en_entier() {
    let fil = lancement_fini("finie");
    let (objet, code, erreur) = fil.objet();
    assert_eq!((code, erreur.as_str()), (1, ""), "b est refusée : la vague n'est pas menée à bout");
    assert_eq!(
        (&objet["schema"], &objet["seals"], &objet["faults"]),
        (&Json::Entier(1), &Json::Entier(0), &Json::Entier(0))
    );
    assert_eq!(objet["launches"].liste().len(), 1);
    let lancement = &objet["launches"][0];
    assert_eq!((lancement["id"].mot(), lancement["state"].mot(), &lancement["exit"]), (V, "ended", &Json::Entier(1)));
    assert_eq!((lancement["version"].mot(), lancement["plan"].mot()), ("0.5.2", HACHE));
    assert_eq!(lancement["repository"].mot(), "/srv/depot");
    assert_eq!(lancement["opened"].mot(), "2026-10-31T21:00:01.000Z");

    // La vague du plan : sa PR et sa CI, sans relecture à elle ; celle du relecteur, qui dit la vague qu'elle sert.
    let (vague, relecture) = (&lancement["waves"][0], &lancement["waves"][1]);
    assert_eq!((vague["id"].mot(), vague["kind"].mot(), &vague["of"]), (V, "plan", &Json::Nul));
    assert_eq!((vague["opened"].mot(), relecture["opened"].mot()), (&*fil.ouverture(V), &*fil.ouverture(R)));
    assert_eq!((vague["objective"].mot(), vague["proof"].mot()), ("Deux fichiers", "cargo test"));
    assert_eq!(vague["branch"].mot(), format!("lydite/vague-{V}"));
    assert_eq!((&vague["pr"]["number"], vague["pr"]["ci"].mot()), (&Json::Entier(12), "green"));
    assert_eq!((vague["pr"]["url"].mot(), vague["pr"]["head"].mot()), ("https://exemple.test/12", SHA));
    assert_eq!((&vague["review"], &vague["refusal"]), (&Json::Nul, &Json::Nul));
    assert_eq!((relecture["id"].mot(), relecture["kind"].mot(), relecture["of"].mot()), (R, "review", V));
    assert_eq!(
        (&relecture["review"]["remarks"], &relecture["review"]["blocking"]),
        (&Json::Entier(3), &Json::Entier(0))
    );
    assert_eq!((relecture["tasks"][0]["state"].mot(), relecture["tasks"][0]["faith"].mot()), ("taken", "observed"));

    // a : assemblée, avec sa fiche et sa seule tentative.
    let a = &vague["tasks"][0];
    assert_eq!((a["name"].mot(), a["id"].mot(), a["title"].mot()), (&*format!("main-{V}-1"), "a", "Tâche a"));
    assert_eq!((a["state"].mot(), a["faith"].mot(), a["merged"].mot()), ("assembled", "observed", SHA));
    let carte = &a["card"];
    assert_eq!(
        (&carte["files"], &carte["protected"]),
        (&textes(&["src/a.rs", "tests/"]), &textes(&[".agents/skills/"]))
    );
    assert_eq!((carte["model"].mot(), carte["retry_model"].mot()), ("haiku", "sonnet"));
    assert_eq!((carte["effort"].mot(), &carte["retry_effort"]), ("low", &Json::Nul));
    assert_eq!((&carte["critical"], &carte["red_first"]), (&Json::Booleen(true), &Json::Booleen(true)));
    assert_eq!(carte["red_files"], textes(&["tests/a.rs", "src/a.rs", "tests/b.rs"]));
    assert_eq!((carte["pins"][0]["file"].mot(), carte["pins"][0]["sha256"].mot()), ("un nom.md", HACHE));
    let jouee = &a["attempts"][0];
    assert_eq!((&jouee["n"], jouee["model"].mot(), jouee["effort"].mot()), (&Json::Entier(1), "haiku", "high"));
    assert_eq!((jouee["outcome"].mot(), jouee["faith"].mot(), &jouee["reason"]), ("green", "observed", &Json::Nul));
    assert_eq!((jouee["provider"].mot(), jouee["wall_asked"].mot()), ("api.exemple.test", "required"));
    assert_eq!((&jouee["wall_active"], &jouee["red_seen"]), (&Json::Booleen(true), &textes(&["tests/a.rs"])));
    assert_eq!(jouee["deadline"].mot(), LOIN);
    assert!(jouee["started"].mot() < jouee["ended"].mot());

    // b : refusée ; sa première tentative dit toute son erreur, et la seconde a un autre modèle.
    let b = &vague["tasks"][1];
    assert_eq!((b["state"].mot(), b["faith"].mot(), &b["depends"]), ("refused", "observed", &textes(&["a"])));
    assert_eq!(b["merged"], Json::Nul);
    let carte = &b["card"];
    assert_eq!((&carte["files"], &carte["critical"]), (&Json::Nul, &Json::Booleen(false)));
    assert_eq!((&carte["effort"], carte["retry_effort"].mot()), (&Json::Nul, "high"));
    assert_eq!((&carte["red_first"], &carte["red_files"]), (&Json::Booleen(false), &textes(&[])));
    assert_eq!((&b["refusal"]["code"], b["refusal"]["rule"].mot()), (&Json::Entier(7008), "La règle"));
    assert_eq!((b["refusal"]["seen"].mot(), b["refusal"]["fix"].mot()), ("vu\nici", "Corrige"));
    let (premiere, relance) = (&b["attempts"][0], &b["attempts"][1]);
    assert_eq!(premiere["reason"].mot(), "7013 vague.hors_fichiers : règle\nchemin en trop");
    assert_eq!((premiere["outcome"].mot(), premiere["model"].mot(), relance["model"].mot()), ("red", "sonnet", "opus"));

    // L'argent : l'estimé et l'abonnement ne se mêlent pas, et une part inconnue se compte sans rien leur ajouter.
    let cout = |objet: &Json| {
        let cles = ["estimated_micro_dollars", "subscription_micro_dollars", "unknown_attempts"];
        cles.map(|cle| if let Json::Entier(n) = objet["cost"][cle] { n } else { panic!("{objet:?}") })
    };
    assert_eq!((cout(a), cout(b), cout(lancement)), ([700, 0, 0], [5, 40, 1], [705, 340, 1]));
}

#[test]
fn chaque_tentative_dit_ses_jetons_sa_duree_et_ses_tours_ou_null() {
    let mut fil = Fil::neuf("jetons");
    fil.copie(V).lancement(V, None);
    let usage = |modele: &str, [entree, sortie, ecrit, lu]: [u64; 4]| {
        format!(
            concat!(
                r#""main":1,"tentative":1,"modele":"{}","entree":{},"sortie":{},"cache_ecrit":{},"cache_lu":{},"#,
                r#""reflexion":9,"micro_dollars":0,"base":"inconnu","foi":"declare""#
            ),
            modele, entree, sortie, ecrit, lu
        )
    };
    fil.depart(V, 1, 1, "opus", LOIN);
    fil.noter("main.usage", V, &usage("claude-haiku-5-5", [1, 2, 3, 4]));
    fil.noter("main.usage", V, &usage("claude-opus-5-6", [10, 20, 30, 4_000_000]));
    // Un message sans aucun jeton : l'objet ne le dit pas comme un modèle qui n'a rien consommé.
    fil.noter("main.usage", V, &usage("<synthetic>", [0; 4]).replace(r#""reflexion":9"#, r#""reflexion":0"#));
    fil.duree(V, 1, 1, "93400", "null").finie(V, 1, 1, "rouge", "constate", "raté");
    // La seconde est tuée avant son résultat : rien au fil, et rien ne se dit nul.
    fil.depart(V, 1, 2, "opus", LOIN).finie(V, 1, 2, "rouge", "constate", "hand: timed out");
    fil.verdict(V, 1, "classee", "constate").fin(V, 1);
    let (objet, _, erreur) = fil.objet();
    assert_eq!(erreur, "");
    let tentatives = &objet["launches"][0]["waves"][0]["tasks"][0]["attempts"];
    let jetons = |modele: &str, [entree, sortie, ecrit, lu]: [u64; 4]| {
        let nombres = [("input", entree), ("output", sortie), ("cache_write", ecrit), ("cache_read", lu)];
        let nombres = nombres.map(|(cle, n)| (cle.to_string(), Json::Entier(n)));
        Json::Objet(nombres.into_iter().chain([("model".to_string(), texte(modele))]).collect())
    };
    let attendus = vec![jetons("claude-haiku-5-5", [1, 2, 3, 4]), jetons("claude-opus-5-6", [10, 20, 30, 4_000_000])];
    let dit = |rang: usize| ["tokens", "duration_ms", "turns"].map(|cle| &tentatives[rang][cle]);
    assert_eq!(dit(0), [&Json::Liste(attendus), &Json::Entier(93_400), &Json::Nul]);
    assert_eq!(dit(1), [&Json::Nul; 3]);
}

#[test]
fn chaque_preuve_rejouee_se_dit_avec_ses_heures() {
    let (objet, _, erreur) = lancement_fini("preuves").objet();
    assert_eq!(erreur, "");
    let vagues = &objet["launches"][0]["waves"];
    let (a, b) = (texte(&format!("main-{V}-1")), texte(&format!("main-{V}-2")));
    assert_eq!((&vagues[0]["tasks"][0]["name"], &vagues[0]["tasks"][1]["name"]), (&a, &b));
    let dites: Vec<[&Json; 5]> = vagues[0]["proof_runs"]
        .liste()
        .iter()
        .map(|jouee| ["kind", "task", "attempt", "started", "ended"].map(|cle| &jouee[cle]))
        .collect();
    // Dans l'ordre du fil, non des débuts, chaque instant à la milliseconde.
    let (un, deux) = (Json::Entier(1), Json::Entier(2));
    let attendues = [
        ["base", "2026-10-31T20:50:00.000Z", "2026-10-31T20:52:30.500Z"],
        ["task", "2026-10-31T21:00:12.001Z", "2026-10-31T21:00:12.002Z"],
        ["red_first", "2026-10-31T21:00:12.003Z", "2026-10-31T21:00:12.004Z"],
        ["merge", "2026-10-31T21:00:15.005Z", "2026-10-31T21:00:15.006Z"],
        ["task", "2026-10-31T21:00:14.007Z", "2026-10-31T21:00:14.008Z"],
        ["task", "2026-10-31T21:00:25.009Z", "2026-10-31T21:00:25.010Z"],
        ["merge", "2026-10-31T21:00:30.011Z", "2026-10-31T21:00:30.012Z"],
    ]
    .map(|mots| mots.map(texte));
    let qui =
        [[&Json::Nul, &Json::Nul], [&a, &un], [&a, &un], [&a, &Json::Nul], [&b, &un], [&b, &deux], [&b, &Json::Nul]];
    let attendues: Vec<[&Json; 5]> = attendues
        .iter()
        .zip(qui)
        .map(|([sorte, debut, fin], [tache, tentative])| [sorte, tache, tentative, debut, fin])
        .collect();
    assert_eq!(dites, attendues);
    assert_eq!(vagues[1]["proof_runs"], Json::Liste(Vec::new()), "un relecteur n'a pas de preuve rejouée");
}

/// La même valeur, sans la clé `cle`, à toute profondeur.
fn sans_la_cle(valeur: &Json, cle: &str) -> Json {
    match valeur {
        Json::Liste(liste) => Json::Liste(liste.iter().map(|valeur| sans_la_cle(valeur, cle)).collect()),
        Json::Objet(objet) => {
            let gardees = objet.iter().filter(|(nom, _)| *nom != cle);
            Json::Objet(gardees.map(|(nom, valeur)| (nom.clone(), sans_la_cle(valeur, cle))).collect())
        }
        autre => autre.clone(),
    }
}

#[test]
fn les_heures_des_preuves_ne_changent_rien_d_autre_a_ce_que_status_dit() {
    let mut fil = lancement_fini("heures");
    // Après la dernière note : une ligne de plus de la vague, qui allongerait la durée du reçu si elle comptait, puis
    // une d'une vague que rien d'autre ne nomme, qui en ouvrirait une.
    let heures = ["2026-10-31T21:01:00.000Z", "2026-10-31T21:02:00.000Z"];
    fil.preuve(V, "fusion", ("2", "null"), heures).preuve("9_9_9", "base", ("null", "null"), heures);
    let sans = fil.sans_les_preuves("sans-heures");
    let (avec, d_avant) = (fil.lydite(&["status"]), sans.lydite(&["status"]));
    let dit = |sortie: &Output| {
        let mots = [&sortie.stdout, &sortie.stderr].map(|octets| String::from_utf8_lossy(octets).into_owned());
        (sortie.status.code(), mots)
    };
    assert_eq!(dit(&avec), dit(&d_avant));
    assert!(dit(&avec).1[0].contains("refused (7008)"), "le texte dit la vague : {:?}", dit(&avec));
    // Sous `--json` non plus : tout le reste de l'objet est le même, et la ligne orpheline n'y est pas.
    let ((avec, code, erreur), (d_avant, code_d_avant, erreur_d_avant)) = (fil.objet(), sans.objet());
    assert_eq!((code, erreur), (code_d_avant, erreur_d_avant));
    assert_eq!(avec["launches"][0]["waves"][0]["proof_runs"].liste().len(), 8);
    let reste = |objet: &Json| sans_la_cle(&objet["launches"], "proof_runs");
    assert_eq!(reste(&avec), reste(&d_avant));
}

#[test]
fn l_objet_n_a_que_les_cles_de_la_page_et_les_a_toutes() {
    // Les clés que la page dit, table par table : celles des titres de l'objet.
    let page = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("docs").join("status-json.md")).unwrap();
    let mut dites: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut titre = String::new();
    for ligne in page.lines() {
        if let Some(neuf) = ligne.strip_prefix("## ").or(ligne.strip_prefix("### ")) {
            titre = neuf.to_string();
        } else if let Some((cle, _)) = ligne.strip_prefix("| `").and_then(|reste| reste.split_once('`')) {
            dites.entry(titre.clone()).or_default().insert(cle.to_string());
        }
    }
    let dites = |titre: &str| -> BTreeSet<&str> { dites[titre].iter().map(String::as_str).collect() };
    let (plein, _, _) = lancement_fini("cles").objet();
    // Un fil troué : une main nue qu'aucune ouverture ne précède.
    let mut troue = Fil::neuf("troue");
    troue.noter("main.debut", V, r#""main":1,"tentative":1"#);
    let (troue, _, _) = troue.objet();
    for objet in [&plein, &troue] {
        assert_eq!(objet.cles(), dites("The object"));
        for lancement in objet["launches"].liste() {
            assert_eq!(lancement.cles(), dites("A launch"));
            assert_eq!(lancement["cost"].cles(), dites("A cost"));
            for vague in lancement["waves"].liste() {
                assert_eq!(vague.cles(), dites("A wave"));
                assert!(vague["proof_runs"].liste().iter().all(|jouee| jouee.cles() == dites("A proof run")));
                for tache in vague["tasks"].liste() {
                    assert_eq!(tache.cles(), dites("A task"));
                    assert_eq!(tache["cost"].cles(), dites("A cost"));
                    for jouee in tache["attempts"].liste() {
                        assert_eq!(jouee.cles(), dites("An attempt"));
                        let jetons = if jouee["tokens"] == Json::Nul { &[] } else { jouee["tokens"].liste() };
                        assert!(jetons.iter().all(|modele| modele.cles() == dites("The tokens of a model")));
                    }
                }
            }
        }
    }
    let taches = &plein["launches"][0]["waves"][0]["tasks"];
    assert_eq!(taches[0]["card"].cles(), dites("A card"));
    assert_eq!(taches[1]["refusal"].cles(), dites("A refusal"));
    assert_eq!(taches[0]["attempts"][0]["tokens"].liste().len(), 1, "les clés d'un modèle se vérifient");
    // Ce que le fil troué ne dit pas vaut `null`, jamais un texte vide.
    let lancement = &troue["launches"][0];
    assert_eq!(lancement["state"].mot(), "unknown");
    for cle in ["exit", "version", "plan", "repository"] {
        assert_eq!(lancement[cle], Json::Nul, "{cle}");
    }
    for cle in ["objective", "branch", "proof", "of", "review", "pr", "refusal"] {
        assert_eq!(lancement["waves"][0][cle], Json::Nul, "{cle}");
    }
    let tache = &lancement["waves"][0]["tasks"][0];
    for cle in ["id", "title", "proof", "refusal", "merged", "card"] {
        assert_eq!(tache[cle], Json::Nul, "{cle}");
    }
    for cle in ["deadline", "ended", "outcome", "faith", "reason", "outage", "model", "effort", "wall_active"] {
        assert_eq!(tache["attempts"][0][cle], Json::Nul, "{cle}");
    }
    for cle in ["tokens", "duration_ms", "turns"] {
        assert_eq!(tache["attempts"][0][cle], Json::Nul, "{cle}");
    }
}

/// L'état et la foi de chaque tâche de la première vague du dernier lancement.
fn etats(objet: &Json) -> Vec<(&str, &str)> {
    let lancement = objet["launches"].liste().last().unwrap();
    lancement["waves"][0]["tasks"].liste().iter().map(|t| (t["state"].mot(), t["faith"].mot())).collect()
}

#[test]
fn chaque_etat_d_une_tache_est_celui_du_texte_de_status() {
    let mut fil = Fil::neuf("etats");
    let ids = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j"];
    let taches: Vec<(&str, &str)> = ids.iter().map(|id| (*id, if *id == "i" { "a\\nf" } else { "" })).collect();
    fil.a_plan(V, &taches);
    fil.depart(V, 1, 1, "m", LOIN).finie(V, 1, 1, "vert", "constate", "fait").verdict(V, 1, "prise", "constate");
    fil.fusion(V, 1);
    // b : assemblée, puis refusée ; la tête de sa fusion ne vaut plus.
    fil.fusion(V, 2);
    fil.noter("vague.refus", V, r#""main":2,"code":7011,"regle":"r","preuve":"p","correction":"c","verif":null"#);
    fil.depart(V, 3, 1, "m", LOIN).finie(V, 3, 1, "rouge", "declare", "la raison");
    fil.verdict(V, 3, "impossible", "declare");
    fil.depart(V, 4, 1, "m", LOIN).finie(V, 4, 1, "rouge", "constate", "raté").verdict(V, 4, "classee", "constate");
    fil.depart(V, 5, 1, "m", LOIN).finie(V, 5, 1, "vert", "constate", "fait").verdict(V, 5, "prise", "constate");
    fil.depart(V, 6, 1, "m", LOIN).finie(V, 6, 1, "vert", "declare", "PREUVE: vert").verdict(V, 6, "prise", "declare");
    fil.depart(V, 7, 1, "m", PASSEE).depart(V, 8, 1, "m", LOIN);
    fil.depart(V, 10, 1, "m", LOIN).finie(V, 10, 1, "rouge", "declare", "dit").verdict(V, 10, "classee", "declare");
    let (objet, code, _) = fil.objet();
    assert_eq!(code, 1);
    let attendus = [
        ("assembled", "observed"),
        ("refused", "observed"),
        ("impossible", "declared"),
        ("set_aside", "observed"),
        ("taken", "observed"),
        ("taken", "declared"),
        ("silent", "inferred"),
        ("running", "inferred"),
        ("waiting", "inferred"),
        ("set_aside", "declared"),
    ];
    assert_eq!(etats(&objet), attendus);
    // Le texte de `lydite status`, tâche par tâche, dit la même chose dans ses mots.
    let mots = [
        "assembled",
        "refused (7011)",
        "impossible (declared): la raison",
        "set aside: raté",
        "taken, waiting to be assembled",
        "taken, declared, not proven, waiting to be assembled",
        "no news since",
        "running, attempt 1",
        "waiting for f",
        "set aside, declared, not proven: dit",
    ];
    let texte = fil.lydite(&["status"]);
    let texte = String::from_utf8(texte.stdout).unwrap();
    for (rang, (id, mot)) in (1..).zip(ids.iter().zip(mots)) {
        let debut = format!("main-{V}-{rang} {id} : {mot}");
        assert!(texte.lines().any(|ligne| ligne.starts_with(&debut)), "pas de ligne « {debut} » :\n{texte}");
    }
    let taches = &objet["launches"][0]["waves"][0]["tasks"];
    assert_eq!((taches[0]["merged"].mot(), &taches[1]["merged"]), (SHA, &Json::Nul));
    // Une main déclarée impossible dit sa raison comme la sienne.
    let c = &taches[2]["attempts"][0];
    assert_eq!((c["outcome"].mot(), c["faith"].mot(), c["reason"].mot()), ("red", "declared", "la raison"));
}

#[test]
fn un_dossier_tenu_dit_running_et_un_dossier_libre_interrupted() {
    let mut fil = Fil::neuf("tenu");
    fil.a_plan(V, &[("a", ""), ("b", "")]).lancement(V, None).depart(V, 1, 1, "m", LOIN);
    let tenu = fil.tenu();
    let (objet, code, _) = fil.objet();
    assert_eq!((objet["launches"][0]["state"].mot(), code), ("running", 1));
    assert_eq!(etats(&objet), [("running", "inferred"), ("waiting", "inferred")]);
    fil.lacher(tenu);
    let (objet, code, erreur) = fil.objet();
    assert_eq!((objet["launches"][0]["state"].mot(), code, erreur.as_str()), ("interrupted", 3, ""));
    assert_eq!(etats(&objet), [("interrupted", "inferred"), ("waiting", "inferred")]);
    assert_eq!(objet["launches"][0]["exit"], Json::Nul);
}

#[test]
fn un_lancement_mort_reste_interrompu_pendant_qu_un_autre_tient_le_dossier() {
    let mut fil = Fil::neuf("mort-puis-tenu");
    let (mort, neuf) = ("1_7_0", "2_8_0");
    fil.copie(mort).lancement(mort, None).depart(mort, 1, 1, "m", LOIN);
    fil.copie(neuf).lancement(neuf, None).depart(neuf, 1, 1, "m", LOIN);
    let tenu = fil.tenu();
    let (objet, _, _) = fil.objet();
    drop(tenu);
    let dits: Vec<(&str, &str)> = objet["launches"]
        .liste()
        .iter()
        .map(|lancement| (lancement["state"].mot(), lancement["waves"][0]["tasks"][0]["state"].mot()))
        .collect();
    assert_eq!(dits, [("interrupted", "interrupted"), ("running", "running")]);
}

#[test]
fn les_vagues_se_groupent_par_lancement() {
    // Chaque cas : les vagues dans l'ordre du fil (son id, si elle a l'empreinte d'un plan, si elle porte la fin), et
    // les lancements attendus.
    type Cas<'a> = (&'a str, &'a [(&'a str, bool, bool)], &'a [&'a [&'a str]]);
    let cas: [Cas<'_>; 7] = [
        ("un lancement", &[("1_7_0", true, false), ("2_7_4", false, true)], &[&["1_7_0", "2_7_4"]]),
        ("un autre processus", &[("1_7_0", false, false), ("2_8_1", false, true)], &[&["1_7_0"], &["2_8_1"]]),
        ("une fin entre deux", &[("1_7_0", false, true), ("2_7_4", false, true)], &[&["1_7_0"], &["2_7_4"]]),
        ("un tirage qui repart", &[("1_7_4", false, false), ("2_7_0", false, true)], &[&["1_7_4"], &["2_7_0"]]),
        ("un plan neuf", &[("1_7_0", false, false), ("2_7_4", true, true)], &[&["1_7_0"], &["2_7_4"]]),
        ("d'autres ids", &[("v", false, false), ("w", false, true)], &[&["v"], &["w"]]),
        (
            "trois vagues",
            &[("1_7_0", false, false), ("2_7_3", false, false), ("3_7_9", false, true)],
            &[&["1_7_0", "2_7_3", "3_7_9"]],
        ),
    ];
    for (rang, (quoi, vagues, attendus)) in cas.iter().enumerate() {
        let mut fil = Fil::neuf(&format!("groupes-{rang}"));
        for (id, plan, fin) in *vagues {
            fil.copie(id).lancement(id, plan.then_some(HACHE));
            if *fin {
                fil.fin(id, 1);
            }
        }
        let (objet, _, _) = fil.objet();
        let lancements = objet["launches"].liste();
        let groupes: Vec<Vec<&str>> =
            lancements.iter().map(|l| l["waves"].liste().iter().map(|vague| vague["id"].mot()).collect()).collect();
        assert_eq!(groupes, *attendus, "{quoi}");
        // Un lancement porte l'id de sa première vague ; un mort sans sa fin, suivi d'un autre, est interrompu.
        assert!(lancements.iter().all(|l| l["id"] == l["waves"][0]["id"]), "{quoi}");
        let (dernier, avant) = lancements.split_last().unwrap();
        assert_eq!(dernier["state"].mot(), "ended", "{quoi}");
        let attendu = if *quoi == "une fin entre deux" { "ended" } else { "interrupted" };
        assert!(avant.iter().all(|l| l["state"].mot() == attendu), "{quoi} : {avant:?}");
    }
}

#[test]
fn le_plafond_d_un_lancement_se_dit_sur_le_lancement_et_vaut_null_sans_lui() {
    // La première vague du lancement le porte : ici la relecture suit la vague d'un plan.
    let mut fil = Fil::neuf("plafond");
    fil.a_plan(V, &[("a", "")]).noter("vague.seuil", V, r#""plafond":40500000,"reserve":20000000"#);
    fil.lancement(V, None).copie(R).lancement(R, None).fin(R, 1);
    let autre = "2000_9_0";
    fil.copie(autre).lancement(autre, None).fin(autre, 1);
    let (objet, _, erreur) = fil.objet();
    let lancements = objet["launches"].liste();
    assert_eq!((lancements.len(), objet["faults"].clone(), erreur.as_str()), (2, Json::Entier(0), ""));
    let plafond = &lancements[0]["ceiling"];
    assert_eq!(plafond["micro_dollars"], Json::Entier(40_500_000));
    assert_eq!(plafond["review_reserve_micro_dollars"], Json::Entier(20_000_000));
    assert_eq!(plafond.cles().len(), 2);
    assert_eq!(lancements[1]["ceiling"], Json::Nul);
    // La page dit ces deux clés, à leur table.
    let page = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("docs").join("status-json.md")).unwrap();
    let page = page.replace("\r\n", "\n");
    let table = page.split_once("### A ceiling\n").unwrap().1.split("\n#").next().unwrap();
    for cle in plafond.cles() {
        assert!(table.contains(&format!("| `{cle}` | integer | ")), "{cle} : {table}");
    }
    assert_eq!(table.matches("\n| `").count(), 2, "{table}");
    // Une ligne mal formée ne donne pas de plafond, et se compte.
    for faux in [
        r#""plafond":40500000"#,
        r#""plafond":40500000,"reserve":"20000000""#,
        r#""plafond":40500000,"reserve":0"#,
        r#""plafond":20000000,"reserve":20000000"#,
        r#""plafond":40500000,"reserve":20000000,"foi":"constate""#,
    ] {
        let mut fil = Fil::neuf("plafond-faux");
        fil.copie(V).noter("vague.seuil", V, faux).lancement(V, None).fin(V, 1);
        let (objet, _, _) = fil.objet();
        assert_eq!((&objet["launches"][0]["ceiling"], &objet["faults"]), (&Json::Nul, &Json::Entier(1)), "{faux}");
    }
}

#[test]
fn le_genre_d_une_vague_vient_de_ses_liens() {
    let (d, v, r, c, s) = ("1_7_0", "2_7_3", "3_7_6", "4_7_9", "5_7_12");
    let mut fil = Fil::neuf("genres");
    fil.copie(d).lancement(d, None).depart(d, 1, 1, "opus", LOIN);
    let consigne = format!(
        concat!(
            r#""main":1,"tentative":1,"role":"decoupeur","consigne":"{HACHE}","systeme":null,"lecons":"","#,
            r#""ecartees":"","mesure":"""#
        ),
        HACHE = HACHE
    );
    fil.noter("main.consigne", d, &consigne);
    fil.a_plan(v, &[("a", "")]).noter("vague.joue", v, &format!(r#""decoupage":"{d}""#)).lancement(v, None);
    fil.copie(r).noter("vague.relecteur", r, &format!(r#""relue":"{v}""#)).lancement(r, None);
    fil.a_plan(c, &[("correction", "")])
        .noter("vague.correction", c, &format!(r#""corrige":"{v}""#))
        .lancement(c, None);
    fil.a_plan(s, &[("ci", "")]).lancement(s, None);
    let (objet, _, _) = fil.objet();
    let vagues = objet["launches"][0]["waves"].liste();
    let genres: Vec<(&str, Option<&str>)> = vagues
        .iter()
        .map(|vague| (vague["kind"].mot(), if vague["of"] == Json::Nul { None } else { Some(vague["of"].mot()) }))
        .collect();
    let attendus =
        [("split", None), ("plan", Some(d)), ("review", Some(v)), ("correction", Some(v)), ("ci_retry", Some(v))];
    assert_eq!(genres, attendus);
    // La dernière note du lancement est de sa dernière vague ; la ligne de son `vague.lancement` n'est pas une note.
    assert_eq!(objet["launches"][0]["updated"].mot(), instant(fil.lignes.len() - 1));
    // Des copies n'ont ni plan, ni lien ; leur preuve est celle que leur ouverture dit.
    let mut fil = Fil::neuf("copies");
    fil.copie(V).lancement(V, None).fin(V, 1);
    let (objet, _, _) = fil.objet();
    let vague = &objet["launches"][0]["waves"][0];
    assert_eq!((vague["kind"].mot(), &vague["of"], &vague["branch"]), ("copies", &Json::Nul, &Json::Nul));
    assert_eq!((&vague["tasks"][0]["id"], vague["tasks"][0]["state"].mot()), (&Json::Nul, "waiting"));
    assert_eq!((vague["proof"].mot(), vague["tasks"][0]["proof"].mot()), ("make", "make"));
}

#[test]
fn le_refus_d_une_vague_est_le_premier_et_les_murs_demandes_se_disent() {
    let mut fil = Fil::neuf("refus");
    fil.a_plan(V, &[("a", ""), ("b", "")]).depart(V, 1, 1, "m", LOIN).depart(V, 2, 1, "m", LOIN);
    for (ligne, mur) in [(5, "demande"), (8, "natif")] {
        assert!(fil.lignes[ligne + 1].contains(r#""mur":"exige""#), "{}", fil.lignes[ligne + 1]);
        fil.lignes[ligne + 1] = fil.lignes[ligne + 1].replace(r#""mur":"exige""#, &format!(r#""mur":"{mur}""#));
    }
    fil.ecrire();
    fil.noter("forge.refus", V, r#""code":7016,"regle":"r1","preuve":"p1","correction":"c1""#);
    fil.noter("forge.refus", V, r#""code":8008,"regle":"r2","preuve":"p2","correction":"c2""#);
    let (objet, _, _) = fil.objet();
    let vague = &objet["launches"][0]["waves"][0];
    assert_eq!((&vague["refusal"]["code"], &vague["pr"]), (&Json::Entier(7016), &Json::Nul));
    let dits = ["rule", "seen", "fix"].map(|cle| vague["refusal"][cle].mot());
    assert_eq!(dits, ["r1", "p1", "c1"]);
    let murs: Vec<&str> = vague["tasks"].liste().iter().map(|tache| tache["attempts"][0]["wall_asked"].mot()).collect();
    assert_eq!(murs, ["requested", "native"]);
}

#[test]
fn les_instants_sont_ceux_des_notes_que_le_rejeu_prend() {
    // Deux vagues d'un lancement, notées dans la même seconde, l'une sans décimale : la dernière note est la seconde.
    let mut fil = Fil::neuf("instants");
    fil.copie("1_7_0").copie("2_7_1");
    fil.lignes[0] = fil.lignes[0].replace(&instant(1), "2026-10-31T21:00:09Z");
    fil.lignes[1] = fil.lignes[1].replace(&instant(2), "2026-10-31T21:00:09.9Z");
    fil.ecrire();
    let (objet, _, _) = fil.objet();
    let lancement = &objet["launches"][0];
    assert_eq!(lancement["opened"].mot(), "2026-10-31T21:00:09.000Z");
    assert_eq!(lancement["updated"].mot(), "2026-10-31T21:00:09.900Z");
    // Une fin qui suit le refus 7004 de sa tâche n'est pas prise : elle ne date pas celle que le rejeu garde.
    let mut fil = Fil::neuf("fin-tardive");
    fil.a_plan(V, &[("a", "")]).depart(V, 1, 1, "m", PASSEE).finie(V, 1, 1, "vert", "constate", "fait");
    let prise = instant(fil.lignes.len());
    fil.noter("vague.refus", V, r#""main":1,"code":7004,"regle":"r","preuve":"p","correction":"c","verif":null"#);
    fil.finie(V, 1, 1, "rouge", "constate", "trop tard");
    let (objet, _, _) = fil.objet();
    let jouee = &objet["launches"][0]["waves"][0]["tasks"][0]["attempts"][0];
    assert_eq!((jouee["outcome"].mot(), jouee["ended"].mot()), ("green", &*prise));
}

#[test]
fn une_main_expiree_et_une_coupure_se_disent() {
    let mut fil = Fil::neuf("expiree");
    fil.a_plan(V, &[("a", ""), ("b", "")]).lancement(V, None);
    // a : son bail passe, elle est refusée en 7004, et son résultat tardif ne compte pas.
    fil.depart(V, 1, 1, "m", PASSEE);
    fil.noter("vague.refus", V, r#""main":1,"code":7004,"regle":"r","preuve":"p","correction":"c","verif":null"#);
    fil.noter(
        "main.perimee",
        V,
        r#""main":1,"tentative":1,"couleur":"vert","foi":"constate","texte":"trop tard","verif":null"#,
    );
    // b : sa première tentative tombe sur une coupure de l'API, la seconde court.
    fil.depart(V, 2, 1, "m", LOIN).finie(V, 2, 1, "rouge", "constate", "API outage (529)");
    fil.noter("main.coupure", V, r#""main":2,"tentative":1,"statut":529"#).depart(V, 2, 2, "m", LOIN);
    let tenu = fil.tenu();
    let (objet, _, _) = fil.objet();
    drop(tenu);
    assert_eq!(etats(&objet), [("refused", "observed"), ("running", "inferred")]);
    let taches = &objet["launches"][0]["waves"][0]["tasks"];
    let expiree = &taches[0]["attempts"][0];
    assert_eq!((&expiree["ended"], &expiree["outcome"]), (&Json::Nul, &Json::Nul));
    let (coupee, reprise) = (&taches[1]["attempts"][0], &taches[1]["attempts"][1]);
    assert_eq!((&coupee["outage"], &reprise["outage"]), (&Json::Entier(529), &Json::Nul));
    // Rien n'a dit ce que ces trois tentatives ont coûté : l'objet le compte, au lieu d'un zéro muet.
    assert_eq!(objet["launches"][0]["cost"]["unknown_attempts"], Json::Entier(3));
}

#[test]
fn un_code_2_ne_laisse_rien_sur_stdout() {
    // Un sceau rompu : la vague qu'il nomme se dit sur stderr, comme sans `--json`.
    let mut rompu = Fil::neuf("rompu");
    rompu.copie(V).noter("vague.sceau", V, &format!(r#""octets":10,"empreinte":"{HACHE}""#));
    // Une autre version du fil.
    let mut autre = Fil::neuf("autre-version");
    autre.copie(V);
    autre.lignes[0] = autre.lignes[0].replace(r#""v":2"#, r#""v":3"#);
    autre.ecrire();
    for (fil, dit) in [(&rompu, "no longer matches the seal of wave 1000_7_0"), (&autre, "lydite : 1002 ")] {
        let (objet, texte) = (fil.lydite(&["status", "--json"]), fil.lydite(&["status"]));
        assert_eq!((objet.status.code(), texte.status.code()), (Some(2), Some(2)));
        assert!(objet.stdout.is_empty(), "{}", String::from_utf8_lossy(&objet.stdout));
        assert_eq!(objet.stderr, texte.stderr, "la même sortie d'erreur que sans --json");
        assert!(String::from_utf8_lossy(&objet.stderr).contains(dit), "{dit}");
    }
    // Un mot de trop.
    for mots in [&["status", "--json", "x"][..], &["status", "x"], &["wait", "--json", "--json"], &["wait", "--n"]] {
        let sortie = rompu.lydite(mots);
        let erreur = String::from_utf8_lossy(&sortie.stderr).into_owned();
        assert_eq!((sortie.status.code(), sortie.stdout.len()), (Some(2), 0), "{mots:?}");
        assert!(erreur.starts_with("lydite : 1006 "), "{erreur}");
        assert!(erreur.contains(&format!("« {} » follows it", mots.last().unwrap())), "{erreur}");
    }
}

#[test]
fn sans_fil_l_objet_est_vide_et_une_ligne_sautee_se_compte() {
    let vide = Fil::neuf("vide");
    let (objet, code, erreur) = vide.objet();
    assert_eq!((&objet["launches"], code, erreur.as_str()), (&Json::Liste(Vec::new()), 0, ""));
    assert!(objet["read_at"].mot().ends_with('Z'));
    let restes: Vec<_> = fs::read_dir(&vide.dossier).unwrap().collect();
    assert!(restes.is_empty(), "la commande n'écrit rien : {restes:?}");
    // Une ligne abîmée : elle est sautée, dite sur stderr, et comptée.
    let mut fil = lancement_fini("sautee");
    let avant = fil.objet().0;
    fil.lignes.insert(2, "{abîmée".into());
    fil.ecrire();
    let (objet, _, erreur) = fil.objet();
    assert_eq!(objet["faults"], Json::Entier(1));
    assert!(erreur.starts_with("lydite : 1001 "), "{erreur}");
    assert_eq!(objet["launches"], avant["launches"], "le reste du fil se lit comme avant");
}

#[test]
fn aucun_controle_ne_sort_et_le_texte_decode_est_celui_du_fil() {
    let mut fil = Fil::neuf("controles");
    fil.a_plan(V, &[("a", "")]).depart(V, 1, 1, "m", LOIN);
    // Un échappement ANSI, DEL, un contrôle C1 et des marques bidirectionnelles, bruts ou échappés dans le fil.
    fil.finie(V, 1, 1, "rouge", "constate", "\\u001b[31m \u{7f} \u{9b}2J \u{202e}gpj é \\\"x\\\" \\\\");
    fil.noter(
        "vague.refus",
        V,
        &format!(
            r#""main":1,"code":7008,"regle":"r","preuve":"{}","correction":"c","verif":null"#,
            "\u{2066}gpj\u{2069}"
        ),
    );
    let sortie = fil.lydite(&["status", "--json"]);
    let dit = String::from_utf8(sortie.stdout).unwrap();
    let ligne = dit.strip_suffix('\n').unwrap();
    let dangereux = |c: char| c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    assert!(!ligne.contains(dangereux), "{ligne:?}");
    let objet = Json::lire(&dit);
    let tache = &objet["launches"][0]["waves"][0]["tasks"][0];
    let raison = tache["attempts"][0]["reason"].mot();
    assert_eq!(raison, "\u{1b}[31m \u{7f} \u{9b}2J \u{202e}gpj é \"x\" \\");
    assert_eq!(tache["refusal"]["seen"].mot(), "\u{2066}gpj\u{2069}");
}

#[test]
fn un_tube_ferme_par_son_lecteur_garde_le_code_de_l_etat() {
    let mut fil = Fil::neuf("tube");
    fil.a_plan(V, &[("a", "")]);
    // Le lecteur est déjà parti quand la commande écrit : ni panique, ni refus, et le code reste celui de l'état.
    let mut enfant = fil.commande(&["status", "--json"]).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    drop(enfant.stdout.take());
    let sortie = enfant.wait_with_output().unwrap();
    assert_eq!((sortie.status.code(), String::from_utf8_lossy(&sortie.stderr).as_ref()), (Some(1), ""));
}

#[test]
fn wait_json_ecrit_l_objet_quand_le_fil_avance() {
    let mut fil = lancement_fini("wait");
    let enfant = fil.commande(&["wait", "--json"]).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let attente = thread::spawn(move || enfant.wait_with_output().unwrap());
    // `wait` ne compte que les notes venues après son départ : il en vient jusqu'à ce qu'il sorte, 30 s au plus.
    let debut = Instant::now();
    while !attente.is_finished() {
        assert!(debut.elapsed() < Duration::from_secs(30), "`wait --json` ne sort pas");
        fil.verdict(R, 1, "prise", "constate");
        thread::sleep(Duration::from_millis(200));
    }
    let sortie = attente.join().unwrap();
    // Ce fil n'a pas de sceau final : `wait` le dit sur stderr, avec ou sans `--json`.
    let erreur = String::from_utf8_lossy(&sortie.stderr);
    assert!(sortie.status.code() == Some(1) && erreur.contains("no closing seal"), "{:?} {erreur}", sortie.status);
    let objet = Json::lire(&String::from_utf8(sortie.stdout).unwrap());
    assert_eq!(objet["launches"][0]["waves"][0], fil.objet().0["launches"][0]["waves"][0]);
}

#[test]
fn le_mot_francais_prend_aussi_json() {
    let fil = lancement_fini("etat");
    let sortie = fil.lydite(&["etat", "--json"]);
    assert_eq!(sortie.status.code(), Some(1));
    let objet = Json::lire(&String::from_utf8(sortie.stdout).unwrap());
    assert_eq!(objet["launches"], fil.objet().0["launches"]);
}
