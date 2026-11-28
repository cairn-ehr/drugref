"""`drugref ingest spl-lab`'s parser wiring (#294 step 3)."""
import argparse

from drugref import cli_spl

_MINIMAL = ["spl-lab", "--openfda", "/tmp/o", "--dailymed", "/tmp/a.zip",
            "--unii-names", "/tmp/UNII_Names.txt", "--release", "r"]


def test_the_subcommand_hands_every_argument_to_the_orchestrator(monkeypatch, capsys):
    parser = argparse.ArgumentParser(prog="drugref")
    cli_spl.add_parser(parser.add_subparsers(dest="source"))
    seen = {}
    monkeypatch.setattr(cli_spl.spl_lab_run, "ingest_spl_lab",
                        lambda conn, **kw: seen.update(kw) or "fake-summary")
    args = parser.parse_args(_MINIMAL)
    assert args.handler(None, args) == 0
    assert {k: str(v) for k, v in seen.items() if k != "progress"} == {
        "openfda_dir": "/tmp/o", "dailymed_parts": "[PosixPath('/tmp/a.zip')]",
        "unii_names": "/tmp/UNII_Names.txt", "release": "r"}
    assert "spl-lab: fake-summary" in capsys.readouterr().out
