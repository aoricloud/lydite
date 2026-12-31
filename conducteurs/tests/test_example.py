"""Le conducteur à recopier (`example.py`), lancé comme Lydite le lance, et la page qui dit le contrat (`README.md`).

Ce que Lydite fait de sa ligne se joue en Rust, dans `src/conduite/lancer/tests/muree/contrat.rs`.
"""

import json
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

DOSSIER = Path(__file__).resolve().parents[1]
EXEMPLE = DOSSIER / "example.py"


def echange():
    return json.loads((DOSSIER / "exchange.json").read_text(encoding="utf-8"))


def page():
    return (DOSSIER / "README.md").read_text(encoding="utf-8")


def tableau(titre):
    """Les noms de la première colonne du tableau sous ce titre de la page."""
    suite = page().split(f"\n## {titre}\n")[1].split("\n## ")[0]
    premieres = re.findall(r"^\| (`[^|]*) \|", suite, re.MULTILINE)
    return [nom for premiere in premieres for nom in re.findall(r"`([^`]+)`", premiere)]


def chemins(objet, avant=""):
    """Le chemin de chaque champ : `usage.input_tokens`. Un modèle s'y écrit `<model>`."""
    for nom, valeur in objet.items():
        chemin = avant + ("<model>" if avant == "modelUsage." else nom)
        if isinstance(valeur, dict):
            yield from chemins(valeur, chemin + ".")
        else:
            yield chemin


class Exemple(unittest.TestCase):
    def setUp(self):
        racine = tempfile.TemporaryDirectory()
        self.addCleanup(racine.cleanup)
        self.bac = Path(racine.name)

    def essayer(self, script=EXEMPLE):
        """`--check`, avec la demande de Lydite : ni tâche, ni clé."""
        demande = {nom: v for nom, v in echange()["request"].items() if nom not in ("consigne", "cle")}
        return subprocess.run(
            [sys.executable, "-I", str(script), "--check"],
            input=json.dumps(demande).encode() + b"\n",
            capture_output=True,
            cwd=self.bac,
            timeout=30,
            check=False,
        )

    def lancer(self, script=EXEMPLE, **demande):
        # Une consigne plus longue qu'un tuyau.
        demande = json.dumps(echange()["request"] | {"consigne": "é" * 100_000} | demande, ensure_ascii=False) + "\n"
        return subprocess.run(
            [sys.executable, "-I", str(script)],
            input=demande.encode(),
            capture_output=True,
            cwd=self.bac,
            timeout=30,
            check=False,
        )

    def test_il_ecrit_une_ligne_et_son_fichier(self):
        rendu = self.lancer()
        self.assertEqual((rendu.returncode, rendu.stderr), (0, b""))
        self.assertEqual(rendu.stdout.count(b"\n"), 1)
        ligne = json.loads(rendu.stdout)
        self.assertGreaterEqual(ligne.pop("duration_ms"), 0)
        self.assertEqual(
            ligne,
            {
                "type": "result",
                "subtype": "success",
                "is_error": False,
                "result": "I wrote example.txt.",
                "usage": {"input_tokens": 0, "output_tokens": 0},
            },
        )
        self.assertEqual((self.bac / "example.txt").read_text(encoding="utf-8"), "hello\n")

    def test_a_blanc_il_dit_que_l_agent_part_et_n_ecrit_rien(self):
        rendu = self.essayer()
        self.assertEqual((rendu.returncode, rendu.stderr), (0, b""))
        (ligne,) = rendu.stdout.splitlines()
        ligne = json.loads(ligne)
        self.assertGreaterEqual(ligne.pop("duration_ms"), 0)
        self.assertEqual(
            ligne,
            {
                "type": "result",
                "subtype": "success",
                "is_error": False,
                "result": "the agent starts",
            },
        )
        self.assertEqual(list(self.bac.iterdir()), [])

    def test_quoi_que_fasse_l_agent_une_seule_ligne_se_lit_et_ses_mots_vont_sur_les_erreurs(self):
        erreur = "error_during_execution"
        cas = {
            'sys.exit("la clé " + request["cle"])': (erreur, "SystemExit: la clé [key]"),
            "raise KeyboardInterrupt": (erreur, "KeyboardInterrupt: "),
            # La réponse part entière, la clé masquée partout.
            'return {"subtype": "success", "result": request["cle"] * 2 + "\\nvert"}': ("success", "[key][key]\nvert"),
            # Un fil que l'agent laisse ne retient pas la sortie.
            'threading.Thread(target=time.sleep, args=(60,)).start(); return {"subtype": "success"}': ("success", ""),
            'return {"subtype": "success", "result": None}': ("success", "None"),
            'return {"subtype": "success", "result": ["une", "liste"]}': ("success", "['une', 'liste']"),
            'return {"subtype": "success", "result": "\\ud83d"}': ("success", "?"),
            'return {"subtype": "success", "result": "fait", "usage": object}': ("success", "fait"),
            'return {"subtype": "error_max_budget_usd", "result": "arrêt"}': ("error_max_budget_usd", "arrêt"),
            'return {"type": "autre", "subtype": "success", "result": "fait"}': ("success", "fait"),
            # La clé, un demi-caractère, ailleurs que dans la réponse ; puis une ligne qui ne se forme pas.
            'return {"subtype": "success", "result": "fait", "note": ["\\ud83d", request["cle"]]}': ("success", "fait"),
            'return {"subtype": "success", "result": "fait", "num_turns": float("nan")}': (erreur, "ValueError: "),
            'ligne = {"subtype": "success"}; ligne["elle"] = ligne; return ligne': (erreur, "ValueError: "),
            # L'agent ôte la clé de sa demande, puis finit, ou la cite dans son erreur.
            'request.pop("cle"); return {"subtype": "success", "result": "fait"}': ("success", "fait"),
            'raise ValueError("refusée : " + request.pop("cle"))': (erreur, "ValueError: refusée : [key]"),
            # Une ligne comme celle de Claude Code : un succès dit en erreur en est une.
            'return {"subtype": "success", "is_error": True, "result": "401"}': ("success", "401"),
            'return "du texte"': (erreur, "TypeError: "),
            'return {"result": "sans fin dite"}': (erreur, "KeyError: 'subtype'"),
        }
        fin = '\nif __name__ == "__main__":\n'
        for corps, (fini, texte) in cas.items():
            with self.subTest(corps=corps):
                code = EXEMPLE.read_text(encoding="utf-8")
                self.assertEqual(code.count(fin), 1)
                travail = "\nimport threading\n\n\ndef work(request):\n    time.sleep(0.05)\n    print('un mot')\n"
                travail += f"    os.system('echo un autre')\n    {corps}\n"
                script = self.bac / "conducteur.py"
                script.write_text(code.replace(fin, travail + fin), encoding="utf-8")
                rendu = self.lancer(script)
                (ligne,) = rendu.stdout.splitlines()
                ligne = json.loads(ligne)
                rate = fini != "success" or '"is_error": True' in corps
                self.assertEqual((ligne["type"], ligne["subtype"], ligne["is_error"]), ("result", fini, rate))
                self.assertTrue(ligne["result"].startswith(texte), ligne)
                self.assertNotIn(echange()["request"]["cle"], rendu.stdout.decode())
                json.dumps(ligne, ensure_ascii=False).encode()  # Lydite refuse la ligne entière pour un demi-caractère
                self.assertGreaterEqual(ligne["duration_ms"], 20)
                self.assertEqual(rendu.returncode, 1 if rate else 0)
                self.assertEqual("usage" in ligne, "usage" in corps, "aucun compte n'est inventé")
                self.assertEqual(rendu.stderr.split(), b"un mot un autre".split())

    def test_un_mot_court_a_la_place_d_une_cle_n_abime_pas_la_ligne(self):
        # Lydite ne cherche rien sous douze signes : un fournisseur sans clé reçoit un mot, que la ligne peut porter.
        for mot in ("none", "token"):
            ligne = json.loads(self.lancer(cle=mot, consigne="none").stdout)
            self.assertIn("input_tokens", ligne["usage"])
        code = EXEMPLE.read_text(encoding="utf-8").replace("I wrote example.txt.", "RED: tests/test_none.py")
        script = self.bac / "conducteur.py"
        script.write_text(code, encoding="utf-8")
        self.assertEqual(json.loads(self.lancer(script, cle="none").stdout)["result"], "RED: tests/test_none.py")

    def test_il_tient_en_peu_de_lignes_et_dans_la_bibliotheque_standard(self):
        code = EXEMPLE.read_text(encoding="utf-8")
        self.assertLess(len(code.splitlines()), 60)
        importes = re.findall(r"^\s*(?:import|from) (\w+)", code, re.MULTILINE)
        self.assertTrue(importes)
        self.assertLessEqual(set(importes), sys.stdlib_module_names)

    def test_la_page_nomme_chaque_champ_de_l_echange(self):
        exemple = echange()
        self.assertEqual(sorted(tableau("What it receives")), sorted(chemins(exemple["request"])))
        rendus = tableau("What it gives back")
        self.assertEqual(sorted(rendus), sorted(chemins(exemple["result"])))
        # Et chacun de ceux du conducteur à recopier.
        self.assertLessEqual(set(chemins(json.loads(self.lancer().stdout))), set(rendus))

    def test_la_commande_de_la_page_marche_et_n_ecrit_rien_dans_le_depot(self):
        (commande,) = re.findall(r"```bash\n(.*?)```", page(), re.DOTALL)
        if sys.platform == "win32":
            self.skipTest("une ligne de shell")
        depot = self.bac / "conducteurs"
        depot.symlink_to(DOSSIER)
        # Deux fois de suite dans le même shell, comme on la recolle.
        rendu = subprocess.check_output(["sh", "-ec", commande * 2], cwd=self.bac, text=True, timeout=60)
        self.assertEqual([json.loads(ligne)["subtype"] for ligne in rendu.splitlines()], ["success"] * 2)
        self.assertEqual([chemin.name for chemin in self.bac.iterdir()], ["conducteurs"])

    def test_la_page_dit_ce_qui_est_essaye_et_mene_a_des_fichiers_qui_existent(self):
        texte = " ".join(page().split())
        self.assertIn("Hermes Agent is the only agent tried", texte)
        self.assertIn("6042", texte)
        for lien in re.findall(r"\]\(([^)#]+)\)", texte):
            if not lien.startswith("https://"):
                self.assertTrue((DOSSIER / lien).exists(), lien)


if __name__ == "__main__":
    unittest.main()
