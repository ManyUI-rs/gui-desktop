# SPDX-FileCopyrightText: 2026 Sébastien Celles
# SPDX-License-Identifier: MIT

# MUI-056 in a real session: what Orca says for ManyUI instruments drawn by
# manyui-desktop. The instruments example (examples/instruments.rs) runs in
# an X11 session (IceWM) with Orca, and in a Wayland compositor (cage); a
# pyatspi probe reads each page's AT-SPI tree in both. Orca is driven with
# the VM's keyboard: flat review (the keypad, desktop layout), the current
# object in full (Orca+KP_5) and the object navigator (Orca+Ctrl+arrows).
# Its speech is recorded twice, never played: Orca's debug log (each
# "SPEECH OUTPUT" line, the text Orca sends) and speech-dispatcher's
# generic output module writing the text and language it would synthesise
# to a file, after speech-dispatcher's own symbol processing.
#
# MUI-057 (UT-34): the names example (examples/names.rs) then runs in the
# Wayland compositor, Arabic then Hebrew, and the probe checks what AT-SPI
# is given of right-to-left text: each text entry's text and the screen's
# language as its "language" text attribute; labels have no Text
# interface, so no language.
{
  pkgs,
  instruments,
}:

let
  lib = pkgs.lib;
  uid = 1000;
  runtime = "/run/user/${toString uid}";
  program = lib.getExe instruments;
  names = "${instruments}/bin/manyui-names";

  # pyatspi (LGPL-2.0, a test tool only) with the AT-SPI and GLib typelibs.
  python = pkgs.python3.withPackages (ps: [
    ps.pyatspi
    ps.pygobject3
  ]);
  probe = pkgs.writeShellScriptBin "atspi-probe" ''
    export GI_TYPELIB_PATH=${
      lib.makeSearchPath "lib/girepository-1.0" [
        pkgs.at-spi2-core
        pkgs.glib.out
        pkgs.gobject-introspection
      ]
    }
    exec ${python}/bin/python3 ${./atspi-probe.py} "$@"
  '';

  # Turn the AT-SPI bus on for the session, as a screen reader does:
  # accesskit_unix waits for IsEnabled or ScreenReaderEnabled.
  enableA11y = pkgs.writeShellScript "enable-a11y" ''
    set -eu
    for property in IsEnabled ScreenReaderEnabled; do
      ${pkgs.systemd}/bin/busctl --user set-property org.a11y.Bus /org/a11y/bus \
        org.a11y.Status "$property" b true
    done
  '';

  # The kiosk's program on Wayland: the French screens, then the English
  # ones, then the names screens in Arabic and Hebrew, each quitting on
  # Escape.
  session = pkgs.writeShellScript "instruments-session" ''
    set -u
    export DBUS_SESSION_BUS_ADDRESS=unix:path=$XDG_RUNTIME_DIR/bus
    ${enableA11y}
    for language in fr en; do
      echo "$language" > "$XDG_RUNTIME_DIR/instruments-run"
      ${program} "$language"
      echo "$language exited $?" >> "$XDG_RUNTIME_DIR/instruments-exits"
    done
    for language in ar he; do
      echo "names-$language" > "$XDG_RUNTIME_DIR/instruments-run"
      ${names} "$language"
      echo "names $language exited $?" >> "$XDG_RUNTIME_DIR/instruments-exits"
    done
    echo done > "$XDG_RUNTIME_DIR/instruments-run"
    exec sleep infinity
  '';

  common = {
    imports = [ "${pkgs.path}/nixos/tests/common/user-account.nix" ];
    services.gnome.at-spi2-core.enable = true;
    # The AT-SPI bus launcher keeps IsEnabled in GSettings, Orca its
    # settings: both need dconf.
    programs.dconf.enable = true;
    i18n.supportedLocales = [
      "en_US.UTF-8/UTF-8"
      "fr_FR.UTF-8/UTF-8"
    ];
    environment.systemPackages = [
      instruments
      probe
    ];
    virtualisation.memorySize = 2048;
  };
in
{
  name = "manyui-desktop-orca-instruments";

  nodes.x11 = {
    imports = [
      common
      "${pkgs.path}/nixos/tests/common/x11.nix"
    ];
    test-support.displayManager.auto.user = "alice";
    virtualisation.resolution = {
      x = 1280;
      y = 1024;
    };
    services.orca.enable = true;
    # speech-dispatcher with one output module, sd_generic, that writes
    # what it would synthesise (language, text) to a file: no audio. The
    # symbol files are speech-dispatcher's defaults, as on a desktop.
    services.speechd = {
      enable = true;
      config = ''
        LogLevel 5
        LogDir "default"
        SymbolsPreproc "char"
        SymbolsPreprocFile "gender-neutral.dic"
        SymbolsPreprocFile "font-variants.dic"
        SymbolsPreprocFile "symbols.dic"
        SymbolsPreprocFile "emojis.dic"
        SymbolsPreprocFile "orca.dic"
        SymbolsPreprocFile "orca-chars.dic"
        AddModule "record" "sd_generic" "record.conf"
        DefaultModule record
      '';
      modules.record = ''
        Debug 0
        GenericExecuteSynth "echo \'$LANGUAGE\' \'$DATA\' >> /tmp/spoken.txt"
        GenericMaxChunkLength 4000
        GenericDelimiters ""
        GenericDefaultCharset "utf-8"
        GenericLanguage "en" "en" "utf-8"
        GenericLanguage "fr" "fr" "utf-8"
        AddVoice "en" "MALE1" "en"
        AddVoice "fr" "MALE1" "fr"
      '';
    };
  };

  nodes.wayland = {
    imports = [ common ];
    services.cage = {
      enable = true;
      user = "alice";
      program = session;
    };
    # cage needs a GPU driver other than the default -vga std.
    virtualisation.qemu.options = [ "-vga none -device virtio-gpu-pci" ];
  };

  testScript = ''
    import json
    import os
    import re
    import shlex
    import time

    RUNTIME = "${runtime}"
    ENV = (
        f"XDG_RUNTIME_DIR={RUNTIME} "
        f"DBUS_SESSION_BUS_ADDRESS=unix:path={RUNTIME}/bus HOME=/home/alice"
    )
    ORCA_LOG = "/tmp/orca-debug.txt"
    SPOKEN = "/tmp/spoken.txt"
    PAGES = 6
    LANGUAGES = {
        "fr": "LANG=fr_FR.UTF-8 LANGUAGE=fr",
        "en": "LANG=en_US.UTF-8 LANGUAGE=en",
    }
    # The AT-SPI role of each instrument, by its widget ID.
    ROLES = {
        "pressure": "level bar", "flow": "level bar", "speed": "level bar",
        "level": "level bar", "temperature": "level bar", "counter": "level bar",
        "yield": "level bar", "valve": "level bar", "availability": "level bar",
        "tower": "image", "pump": "image", "spare": "image", "cells": "image",
        "line2": "panel",
    }
    ORDER = [
        ["pressure", "flow"], ["speed", "level"], ["temperature", "tower"],
        ["pump", "spare", "cells"], ["counter", "yield"],
        ["valve", "availability", "line2"],
    ]
    report = {"atspi": {}, "speech": {}, "names": {}}


    def user(command, extra=""):
        return f"runuser -u alice -- env {ENV} {extra} {command}"


    def probe(*args):
        return user("atspi-probe " + " ".join(shlex.quote(a) for a in args))


    def wait_probe(machine, *args):
        try:
            out = machine.wait_until_succeeds(probe(*args), timeout=90)
        except Exception:
            status, out = machine.execute(probe("dump") + " 2>&1 | head -c 6000")
            print(f"diagnose dump: {status}\n{out}")
            machine.screenshot("failure")
            raise
        return json.loads(out.strip().splitlines()[-1])


    def instruments_of(machine, language, page):
        """The page's tree; each instrument node checked and kept."""
        tree = json.loads(machine.succeed(probe("dump")))
        nodes = [n for n in tree if n["role"] in ("level bar", "image", "panel") and n["name"]]
        found = []
        for node in nodes:
            print(f"ATSPI {machine.name} {language} {page}: {json.dumps(node, ensure_ascii=False)}")
            found.append(node)
        report["atspi"].setdefault(machine.name, {}).setdefault(language, {})[str(page)] = found
        return found


    NBSP, NNBSP, MINUS = "\u00a0", "\u202f", "\u2212"
    # Each instrument's AT-SPI name, which Orca's flat review says alone:
    # its name and what the drawing shows, as drawn, in the screen's
    # language.
    NAMES = {
        "fr": {
            "pressure": "Pression d’entrée, 4,2 bar, dans la plage normale",
            "flow": "Débit, 38 m³/h",
            "speed": "Vitesse, 1 450 tr/min",
            "level": "Niveau, 1,2 m",
            "temperature": "Température, 62 °C",
            "tower": f"Colonne lumineuse, Défaut{NBSP}: clignotant, "
            f"Attention{NBSP}: éteint, Marche{NBSP}: allumé",
            "pump": "Pompe 1, Marche, allumé",
            "spare": "Pompe 2, Arrêt, éteint",
            "cells": f"Charge des lignes, A{NBSP}: 40 %, B{NBSP}: 75 %, C{NBSP}: 90 %",
            "counter": "Compteur, 12 345,6",
            "yield": f"Rendement, 92 %, écart à la cible{NBSP}: +2",
            "valve": "Ouverture de vanne, 35 %",
            "availability": f"Disponibilité, 87 %, écart à la cible{NBSP}: {MINUS}3 %",
            "line2": f"Colonne ligne 2, Défaut{NNBSP}: allumé",
        },
        "en": {
            "pressure": "Inlet pressure, 4.2 bar, in the normal range",
            "flow": "Flow, 38 m³/h",
            "speed": "Speed, 1,450 rpm",
            "level": "Level, 1.2 m",
            "temperature": "Temperature, 62 °C",
            "tower": "Stack light, Fault: blinking, Warning: off, Running: on",
            "pump": "Pump 1, Running, on",
            "spare": "Pump 2, Stopped, off",
            "cells": "Line load, A: 40 %, B: 75 %, C: 90 %",
            "counter": "Counter, 12,345.6",
            "yield": "Yield, 92%, from target: +2",
            "valve": "Valve opening, 35 %",
            "availability": f"Availability, 87 %, from target: {MINUS}3 %",
            "line2": "Line 2 stack light, Fault: on",
        },
    }
    # Orca's role names, by AT-SPI role and language.
    SPOKEN_ROLES = {
        "fr": {"level bar": "barre de niveau", "image": "image", "panel": "tableau de bord"},
        "en": {"level bar": "level bar", "image": "image", "panel": "panel"},
    }


    def check_roles(found, page, language):
        """Roles and names as mapped; no instrument has a Value interface."""
        ids = ORDER[page - 1]
        roles = sorted(n["role"] for n in found)
        assert roles == sorted(ROLES[i] for i in ids), (page, roles)
        names = sorted(n["name"] for n in found)
        assert names == sorted(NAMES[language][i] for i in ids), (page, names)
        for node in found:
            assert node["value"] is None, node


    def check_speech(language, entries):
        """What Orca said: each instrument's whole name in flat review, then
        its name and role from the object navigator and Orca+KP_5; never a
        number as Python writes it on a French screen, never "blank", never
        a text said twice."""
        blank = {"fr": "vide", "en": "blank"}[language]
        for page, ids in enumerate(ORDER, start=1):
            mine = [e for e in entries if e["step"].startswith(f"p{page} ")]
            lines = [e["said"] for e in mine if "review next line" in e["step"]]
            objects = [e["said"] for e in mine if "navigator" in e["step"]]
            for i in ids:
                name = NAMES[language][i]
                role = SPOKEN_ROLES[language][ROLES[i]]
                assert [name] in lines, (language, page, i, lines)
                said = next((o for o in objects if o and o[0] == name), None)
                assert said is not None, (language, page, i, objects)
                assert len(said) > 1 and said[1].startswith(role), (language, i, said)
            for e in mine:
                for text in e["said"]:
                    assert text != blank, (language, e)
                    if language == "fr":
                        assert not re.search(r"\d\.\d", text), (language, e)
        for e in entries:
            for text in e["said"]:
                half = len(text) // 2
                assert not (half > 8 and text[:half].strip() == text[half:].strip(" .")), e


    steps = []


    def orca_call(path, method, signature="", *args):
        quoted = " ".join(shlex.quote(a) for a in args)
        return x11.execute(user(
            f"busctl --user call org.gnome.Orca.Service /org/gnome/Orca/Service{path} "
            f"{method} {signature} {quoted}"
        ))


    def recorded():
        """Every line speech-dispatcher's module wrote: language, then text."""
        out = x11.succeed(f"cat {SPOKEN} 2>/dev/null || true")
        return out.splitlines()


    def spoken():
        """Every text Orca sent to speech, in order (its debug log is only
        whole once Orca has quit: Python buffers it)."""
        out = x11.succeed(f"grep -a 'SPEECH OUTPUT:' {ORCA_LOG} || true")
        said = []
        for line in out.splitlines():
            m = re.search(r"SPEECH OUTPUT: '(.*?)' \{", line) or re.search(
                r"SPEECH OUTPUT: '(.*)'", line
            )
            if m:
                said.append(m.group(1))
        return said


    def mark():
        """A marker spoken through Orca's own queue, between two steps."""
        n = len(steps) + 1
        orca_call("", "org.gnome.Orca.Service PresentMessage", "s", f"zz{n}zz")
        x11.wait_until_succeeds(f"grep -a -q ' zz{n}zz$' {SPOKEN}", timeout=30)
        return n


    def say(key, language, step):
        """Press key after a marker; its speech is what follows the marker."""
        n = mark()
        steps.append({"n": n, "language": language, "step": step, "key": key})
        x11.send_key(key)
        before, quiet = len(recorded()), 0.0
        for _ in range(16):
            time.sleep(0.5)
            now = len(recorded())
            quiet = quiet + 0.5 if now == before else 0.0
            before = now
            if quiet >= 2.0:
                break


    def split(texts, marker):
        by_n, current = {}, None
        for text in texts:
            m = re.fullmatch(marker, text)
            if m:
                current = int(m.group(1))
                by_n[current] = []
            elif current is not None:
                by_n[current].append(text)
        return by_n


    def end_mark(language):
        n = mark()
        steps.append({"n": n, "language": language, "step": "end", "key": ""})


    def segments(language):
        """What Orca said for each step of language, and what speech-dispatcher
        would have synthesised, by the markers (after Orca quit)."""
        said = split(spoken(), r"zz(\d+)zz")
        synthesised = split(recorded(), r"\S+ zz(\d+)zz")
        out = []
        for step in steps:
            if step["language"] == language and step["step"] != "end":
                entry = dict(
                    step,
                    said=said.get(step["n"], []),
                    synthesised=synthesised.get(step["n"], []),
                )
                print(f"ORCA {language} {step['step']} [{step['key']}]: "
                      f"{json.dumps(entry['said'], ensure_ascii=False)}")
                print(f"SPEECHD {language} {step['step']}: "
                      f"{json.dumps(entry['synthesised'], ensure_ascii=False)}")
                out.append(entry)
        report["speech"][language] = out
        with open(os.path.join(os.environ["out"], "report.json"), "w", encoding="utf-8") as f:
            json.dump(report, f, ensure_ascii=False, indent=1)
        check_speech(language, out)
        return out


    start_all()

    with subtest("Wayland: each page's instruments over AT-SPI, French then English"):
        wayland.wait_for_file(f"{RUNTIME}/wayland-0.lock")
        for language in ("fr", "en"):
            wayland.wait_until_succeeds(
                f"grep -qx {language} {RUNTIME}/instruments-run", timeout=90
            )
            for page in range(1, PAGES + 1):
                wait_probe(wayland, "has", "*", rf"\({page}/{PAGES}\)")
                found = instruments_of(wayland, language, page)
                check_roles(found, page, language)
                wayland.screenshot(f"wayland-{language}-{page}")
                wayland.send_key("ret")
            wait_probe(wayland, "has", "*", rf"\(1/{PAGES}\)")
            wayland.send_key("esc")

    # Each entry of the names example, by its AT-SPI name (its label), and
    # its text (examples/names.rs).
    FILE_NAMES = {
        "ar": {
            "اسم الملف": "تقرير-٢٠٢٤.pdf",
            "العنوان": "بِسْمِ",
            "اسم مختلط": "pdf.2024-تقرير",
            "الرقم": "2024-12-25",
        },
        "he": {
            "שם הקובץ": "דוח-שנתי.pdf",
            "כותרת": "שָׁלוֹם",
            "שם מעורב": "pdf.2024-חוד",
            "מספר": "2024-12-25",
        },
    }

    with subtest("Wayland: file names in Arabic and Hebrew, their language over AT-SPI"):
        for language in ("ar", "he"):
            wayland.wait_until_succeeds(
                f"grep -qx names-{language} {RUNTIME}/instruments-run", timeout=90
            )
            first = next(iter(FILE_NAMES[language]))
            wait_probe(wayland, "has", "entry", re.escape(first))
            tree = json.loads(wayland.succeed(probe("dump")))
            entries = [n for n in tree if n["role"] == "entry"]
            labels = [n for n in tree if n["role"] == "label"]
            for node in entries + labels:
                print(f"ATSPI names {language}: {json.dumps(node, ensure_ascii=False)}")
            report["names"][language] = {"entries": entries, "labels": labels}
            texts = {n["name"]: n.get("text", {}).get("text") for n in entries}
            assert texts == FILE_NAMES[language], texts
            for node in entries:
                assert "Text" in node["interfaces"], node
                attributes = node["text"]["defaultAttributes"]
                assert isinstance(attributes, dict), node
                assert attributes.get("language") == language, node
            assert labels, tree
            for node in labels:
                assert "Text" not in node["interfaces"], node
            wayland.screenshot(f"wayland-names-{language}")
            wayland.send_key("esc")
        wayland.wait_until_succeeds(f"grep -qx done {RUNTIME}/instruments-run", timeout=60)
        print(wayland.succeed(f"cat {RUNTIME}/instruments-exits"))

    x11.wait_for_x()
    x11.wait_for_file(f"{RUNTIME}/bus")
    x11.succeed(user("${enableA11y}"))

    for language in ("fr", "en"):
        locale = LANGUAGES[language]
        with subtest(f"X11, {language}: Orca starts and the window opens"):
            x11.succeed(f"rm -f {ORCA_LOG}")
            x11.succeed(
                user(f"orca --replace --debug-file={ORCA_LOG} > /tmp/orca-{language}.log 2>&1 &",
                     f"DISPLAY=:0 {locale}")
            )
            x11.wait_until_succeeds(
                user("busctl --user status org.gnome.Orca.Service"), timeout=90
            )
            x11.wait_until_succeeds(f"grep -a -q 'SPEECH OUTPUT:' {ORCA_LOG}", timeout=60)
            # No key echo: only what the keys make Orca present.
            orca_call("/TypingEchoPresenter", "org.gnome.Orca.Module ExecuteRuntimeSetter",
                      "sv", "KeyEchoEnabled", "b", "false")
            time.sleep(3)
            x11.succeed(
                user(f"${program} {language} > /tmp/instruments-{language}.log 2>&1 &",
                     f"DISPLAY=:0 {locale}")
            )
            wait_probe(x11, "has", "*", rf"\(1/{PAGES}\)")
            time.sleep(4)
            print(f"ORCA {language} start: {json.dumps(spoken(), ensure_ascii=False)}")

        for page in range(1, PAGES + 1):
            with subtest(f"X11, {language}, page {page}: flat review and object navigator"):
                wait_probe(x11, "has", "*", rf"\({page}/{PAGES}\)")
                found = instruments_of(x11, language, page)
                check_roles(found, page, language)
                x11.screenshot(f"x11-{language}-{page}")
                say("insert-kp_7", language, f"p{page} review home")
                for line in range(1, 9):
                    say("kp_9", language, f"p{page} review next line {line}")
                    say("insert-kp_5", language, f"p{page} review object {line}")
                # Leave flat review, back to the focus (the first choice).
                say("kp_subtract", language, f"p{page} review off")
                for step in range(1, 7):
                    say("insert-ctrl-right", language, f"p{page} navigator next {step}")
                # A key the app takes: the next page.
                say("ret", language, f"p{page} next page")

        with subtest(f"X11, {language}: the app and Orca quit"):
            end_mark(language)
            x11.send_key("esc")
            orca_call("", "org.gnome.Orca.Service Quit")
            x11.wait_until_fails(user("busctl --user status org.gnome.Orca.Service"), timeout=30)
            time.sleep(2)
            segments(language)
            x11.succeed(f"cp {ORCA_LOG} /tmp/orca-debug-{language}.txt")
            x11.copy_from_machine(f"/tmp/orca-debug-{language}.txt", "orca")

    with subtest("Records: the speech, speech-dispatcher's text and the trees"):
        x11.succeed(f"touch {SPOKEN}; cp {SPOKEN} /tmp/spoken-copy.txt")
        x11.copy_from_machine("/tmp/spoken-copy.txt", "orca")
        print(x11.succeed("cat /tmp/spoken-copy.txt | head -c 20000"))
        with open(os.path.join(os.environ["out"], "report.json"), "w", encoding="utf-8") as f:
            json.dump(report, f, ensure_ascii=False, indent=1)
        print("REPORT " + json.dumps(report, ensure_ascii=False))
  '';
}
