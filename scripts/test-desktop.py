"""Exercise the macOS GPUI driver and CLI together, using disposable data and real Ruff."""

import json
import os
import select
import subprocess
import tempfile
import time
from pathlib import Path


def wait_for(description, probe):
    deadline = time.monotonic() + 10
    while time.monotonic() < deadline:
        result = probe()
        if result:
            return result
        time.sleep(0.05)
    raise TimeoutError(description)


def journey(binaries, root, lang, *, replay=False, cases=False):
    ru = lang == "ru"
    home, project = root / "home", root / "project"
    home.mkdir()
    project.mkdir()
    source = project / "demo.py"
    original = "print(missing)\n"
    source.write_text(original)
    env = dict(os.environ, BURNISH_HOME=str(home))
    cli = binaries / "burnish"

    def read(*args, code=0):
        result = subprocess.run(
            [cli, *args], env=env, capture_output=True, check=False, timeout=10
        )
        assert result.returncode == code, result
        return json.loads(result.stdout)

    def drive(command):
        app.stdin.write(command + "\n")
        app.stdin.flush()
        if not select.select([app.stdout], [], [], 10)[0]:
            raise TimeoutError(command)
        reply = json.loads(app.stdout.readline())
        assert reply["ok"], (command, reply)
        return reply

    def element(name):
        def ready():
            for item in drive("find id:" + name)["elements"]:
                if item["visible"] and not item["disabled"]:
                    return item

        return wait_for(name, ready)

    def click(name, label=None):
        item = element(name)
        if label:
            assert item["label"] == label, item
        drive("click id:" + name)
        drive("frame 2")

    def exercise():
        if ru:
            click("language")
            wait_for("language", lambda: element("language")["label"] == "RU")
        else:
            click("theme")
        click("light", "Лёгкая" if ru else "Light")
        click("check", "Проверить" if ru else "Run check")
        click("list", "Список" if ru else "List")
        click("grid", "Таблица" if ru else "Table")
        click("rule-detail", "Правило" if ru else "Rule")
        detail = read("finding", "1", "1", "--lang", lang, "--format", "json")
        assert (
            detail["finding"]["code"] == "F821"
            and "missing" in detail["finding"]["message"]
        )
        assert detail["rule"]["language"] == lang and detail["rule"]["description"]
        assert detail["example"].startswith(
            "Определите имя" if ru else "Define the name"
        )
        assert detail["context"][0] == [1, original.strip()]
        click("status-timings")
        click("pin", "Закрепить базу" if ru else "Pin baseline")
        click("confirm")
        wait_for("pinned run", lambda: read("history")[0][3])
        click("checks")
        click("check")
        wait_for("second check", lambda: len(read("history")) == 2)
        second = read("results", "2", "--format", "json", code=1)
        assert (
            second["compared_to"] == 1 and second["findings"][0]["change"] == "existing"
        )
        click("history")
        click("run-2")
        click("exclude-finding", "Исключить…" if ru else "Exclude…")
        menu = wait_for(
            "exclusion menu", lambda: drive("find role:menuitem")["elements"]
        )
        assert [item["label"] for item in menu] == ["В файле…" if ru else "In file…"]
        drive("key down")
        drive("key enter")
        click("confirm")
        wait_for("file exclusion", lambda: read("exclusions", "--project", project))
        assert read("results", "2", "--format", "json")["total"] == 0
        included = read(
            "results", "2", "--include-excluded", "--format", "json", code=1
        )
        assert included["findings"][0]["excluded"]
        overlap()
        assert source.read_text() == original and list(project.iterdir()) == [source]

    def overlap():
        # Hold the queue without relying on how quickly a real project finishes.
        settings = home / "settings.toml"
        text = settings.read_text()
        assert "[profiles]" in text
        settings.write_text(
            text.replace("[profiles]", '[profiles]\nqueue_test = ["delay-standard"]')
            + """
[presets.delay-standard]

[tools.delay]
trusted = true
executable = "/bin/sleep"
args = ["30"]
parser = { format = "text" }
"""
        )
        command = [cli, "check", project, "--profile", "queue_test"]
        with subprocess.Popen(command, env=env, stdout=subprocess.DEVNULL) as owner:
            try:

                def active():
                    jobs = read("jobs")
                    return jobs and jobs[0][2:] == ["CLI", "delay"] and jobs[0]

                job = wait_for("CLI owner", active)
                click("check")
                wait_for(
                    "desktop queued",
                    lambda: any(
                        row[2:] == ["Desktop", "queued"] for row in read("jobs")
                    ),
                )
                click("stop", "Отменить" if ru else "Cancel")
                wait_for("only CLI active", lambda: read("jobs") == [job])
                element("check")
                click("dismiss", "Закрыть сообщение" if ru else "Dismiss message")
                wait_for(
                    "message closed", lambda: not drive("find id:dismiss")["count"]
                )
            finally:
                for row in read("jobs"):
                    if row[2] == "CLI":
                        subprocess.run(
                            [cli, "cancel", str(row[0])], env=env, check=True, timeout=5
                        )
                owner.wait(timeout=10)
            assert owner.returncode == 2 and not read("jobs")

    def exercise_replay():
        if ru:
            click("language")
            click("theme")
        click("history")
        click("replay-1")
        element("replay-launch")
        click("replay-2")
        element("replay-launch")
        click("replay-details")
        click("replay-rule-0")
        click("replay-unchanged")
        click("replay-rule-0")
        click("replay-saved")
        element("replay-launch")
        click("replay-details")
        before = (home / "settings.toml").read_bytes()
        click("replay-launch", "Запустить" if ru else "Run")
        wait_for("replay recorded", lambda: len(read("history")) == 4)
        assert read("results", "4", "--format", "json", code=1)["findings"][0]["code"] == "F821"
        assert (home / "settings.toml").read_bytes() == before
        click("history")
        click("replay-2")
        click("replay-launch")
        wait_for("live replay recorded", lambda: len(read("history")) == 5)
        assert read("results", "5", "--format", "json")["total"] == 0
        assert source.read_text() == original

    def exercise_cases():
        if ru:
            click("language")
            click("theme")
        click("tools")
        click("tools-editor")
        click("saved-tools")
        wait_for("tool menu", lambda: drive("find role:menuitem")["elements"])
        drive("key down")
        drive("key enter")
        drive("frame 3")
        before = settings.read_bytes()
        click("tool-tests")
        click("case-examples")
        element("case-run-all")
        saved = home / "tool-tests" / "shellcheck.json"
        suite = json.loads(saved.read_text())
        assert len(suite) == 6
        click("case-run-all")
        element("case-run")
        click("case-row-1", "Предупреждение · Расхождение" if ru else "Warning · Mismatch")
        click("case-edit")
        click("case-raw")
        click("case-form")
        click("case-try")
        element("case-save")
        click("case-save")
        element("case-run-all")
        assert json.loads(saved.read_text()) == suite
        click("case-back")
        click("tool-tests")
        click("case-row-5")
        click("case-run")
        element("case-edit")
        assert element("case-row-5")["label"].endswith("Пройден" if ru else "Passed")
        click("case-back")
        if not ru:
            click("preview")
            click("confirm")
            click("test-from-result")
            element("case-save")
            assert len(json.loads(saved.read_text())) == 6
            click("case-save")
            element("case-row-6")
            fresh = json.loads(saved.read_text())[-1]
            assert fresh["sample"]["event"] == {"exit": 0}
            assert fresh["sample"]["stdout"] == "[]\n"
            assert fresh["expected"]["status"] == "passed"
            click("case-delete")
            click("confirm")
            element("case-run-all")
            assert json.loads(saved.read_text()) == suite
        assert settings.read_bytes() == before
        assert not read("history")
        assert source.read_text() == original

    if cases:
        settings = home / "settings.toml"
        settings.write_text(
            f'[projects."{project}"]\nlanguages = ["shell"]\n'
            '[tools.shellcheck]\nexecutable = "/bin/echo"\nargs = ["[]"]\n'
            'trusted = false\nfindings = [1]\nparser = {format = "json", severity = {warning = "info"}}\n'
        )
    if replay:
        for _ in range(3):
            read("check", project, "--level", "light", "--format", "json", code=1)
        (home / "settings.toml").write_text(
            '[presets.ruff-light]\nrules = ["F401", "E501", "F841"]\n'
        )
    size = "960x580" if ru else ("1250x1200" if cases else "1280x800")
    with subprocess.Popen(
        [binaries / "burnish-desktop", project],
        env=dict(env, GPUI_KIT_DRIVER="stdin", GPUI_KIT_DRIVER_SIZE=size),
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        text=True,
    ) as app:
        try:
            if cases:
                exercise_cases()
            elif replay:
                exercise_replay()
            else:
                exercise()
            drive("quit")
            assert app.wait(timeout=10) == 0
        finally:
            if app.poll() is None:
                app.kill()


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Run with Python assertions enabled")
    subprocess.run(
        ["cargo", "build", "--locked", "--workspace", "--bins", "--features", "driver"],
        check=True,
    )
    metadata = subprocess.check_output(
        ["cargo", "metadata", "--no-deps", "--format-version", "1"]
    )
    binaries = Path(json.loads(metadata)["target_directory"]) / "debug"
    for language in ("en", "ru"):
        with tempfile.TemporaryDirectory() as directory:
            journey(binaries, Path(directory).resolve(), language)
            print(f"{language} desktop journey passed")
        with tempfile.TemporaryDirectory() as directory:
            journey(binaries, Path(directory).resolve(), language, replay=True)
            print(f"{language} replay journey passed")
        with tempfile.TemporaryDirectory() as directory:
            journey(binaries, Path(directory).resolve(), language, cases=True)
            print(f"{language} tool tests journey passed")
