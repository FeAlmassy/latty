"""Roda as células de um notebook para o latty, guardando as variáveis.

Só usa o que vem com o Python (3.8 ou mais novo). Recebe pedidos e devolve
resultados, um JSON por linha; o que os programas escrevem chega pelos mesmos
caminhos de sempre (1 e 2), que aqui são desviados.
"""

import ast
import base64
import builtins
import importlib.util
import io
import json
import os
import queue
import re
import signal
import subprocess
import sys
import threading
import time
import traceback
import types

MAX_TEXT = 2_000_000
MARK = b"\0fim do latty\1"

wire = os.fdopen(os.dup(1), "wb", buffering=0)
asks = os.fdopen(os.dup(0), "rb")
os.dup2(os.open(os.devnull, os.O_RDONLY), 0)

lock = threading.RLock()
pending = []
written = 0
running = False


def send(**message):
    data = json.dumps(message).encode() + b"\n"
    with lock:
        while data:
            data = data[wire.write(data) :]


def flush():
    """Manda o texto juntado até aqui."""
    with lock:
        now, pending[:] = pending[:], []
        for name, text in now:
            send(kind="stream", name=name, text=text)


def write(name, text):
    global written
    with lock:
        if written > MAX_TEXT:
            return
        written += len(text)
        if written > MAX_TEXT:
            text += "\n[texto demais: o resto não aparece]\n"
        if pending and pending[-1][0] == name:
            pending[-1] = (name, pending[-1][1] + text)
        else:
            pending.append((name, text))


def tick():
    while True:
        time.sleep(0.05)
        flush()


class Bytes(io.RawIOBase):
    def __init__(self, name):
        self.stream = name

    def writable(self):
        return True

    def write(self, data):
        write(self.stream, bytes(data).decode("utf-8", "replace"))
        return len(data)


class Out(io.TextIOBase):
    """O `print` passa por aqui, na ordem certa com os gráficos."""

    encoding = "utf-8"
    errors = "replace"

    def __init__(self, name, fd):
        self.stream, self.fd, self.buffer = name, fd, Bytes(name)

    def writable(self):
        return True

    def write(self, text):
        if not isinstance(text, str):
            raise TypeError("write() precisa de texto")
        write(self.stream, text)
        return len(text)

    def fileno(self):
        return self.fd


class Pipe:
    """O que outros programas escrevem direto no caminho 1 ou 2."""

    def __init__(self, name, fd):
        self.fd, self.done = fd, threading.Event()
        end, start = os.pipe()
        os.dup2(start, fd)
        os.close(start)
        threading.Thread(target=self.read, args=(name, end), daemon=True).start()

    def read(self, name, end):
        rest = b""
        while True:
            data = rest + os.read(end, 65536)
            # o fim pode chegar partido em dois
            cut = next((n for n in range(len(MARK) - 1, 0, -1) if data.endswith(MARK[:n])), 0)
            data, rest = data[: len(data) - cut], data[len(data) - cut :]
            ended = MARK in data
            data = data.replace(MARK, b"")
            if data:
                write(name, data.decode("utf-8", "replace"))
            if ended:
                self.done.set()

    def drain(self):
        self.done.clear()
        os.write(self.fd, MARK)
        self.done.wait(1)


def call(obj, name, **options):
    if isinstance(obj, type):
        return None
    try:
        method = getattr(obj, name, None)
        return method(**options) if callable(method) else None
    except Exception:
        return None


KINDS = [
    ("image/png", "_repr_png_"),
    ("image/jpeg", "_repr_jpeg_"),
    ("image/svg+xml", "_repr_svg_"),
    ("text/html", "_repr_html_"),
    ("text/markdown", "_repr_markdown_"),
    ("text/latex", "_repr_latex_"),
]


def bundle(obj):
    """Os jeitos que este objeto tem de aparecer."""
    data, meta = {}, {}
    if isinstance(obj, Figure_types()):
        png, size = picture(obj)
        data["image/png"], meta["image/png"] = png, size
    whole = call(obj, "_repr_mimebundle_", include=None, exclude=None)
    if isinstance(whole, tuple) and len(whole) == 2:
        whole, more = whole
        meta.update(more or {})
    if isinstance(whole, dict):
        data.update(whole)
    for mime, name in KINDS:
        if mime in data:
            continue
        value = call(obj, name)
        if isinstance(value, tuple) and len(value) == 2:
            value, meta[mime] = value
        if value is not None:
            data[mime] = value
    for mime, value in data.items():
        if isinstance(value, bytes):
            data[mime] = base64.b64encode(value).decode()
    if "text/plain" not in data:
        data["text/plain"] = plain(obj)
    return data, meta


def plain(obj):
    if type(obj) in (dict, list, tuple, set):
        import pprint

        try:
            return pprint.pformat(obj, width=79, compact=True, sort_dicts=False)
        except TypeError:
            pass
    return repr(obj)


def Figure_types():
    figure = sys.modules.get("matplotlib.figure")
    return (figure.Figure,) if figure else ()


def picture(figure):
    """O gráfico como imagem, com o dobro de pontos para ficar nítido."""
    out = io.BytesIO()
    figure.savefig(
        out, format="png", dpi=figure.dpi * 2, bbox_inches="tight", facecolor=figure.get_facecolor()
    )
    png = out.getvalue()
    width, height = (int.from_bytes(png[i : i + 4], "big") // 2 for i in (16, 20))
    return base64.b64encode(png).decode(), {"width": width, "height": height}


def display(*objects, **_):
    for obj in objects:
        data, meta = bundle(obj)
        flush()
        send(kind="display", data=data, metadata=meta)


def show_figures():
    """Mostra e fecha os gráficos abertos, como o Jupyter."""
    plt = sys.modules.get("matplotlib.pyplot")
    if plt is None or not hasattr(plt, "get_fignums"):
        return
    try:
        for number in plt.get_fignums():
            display(plt.figure(number))
    finally:
        plt.close("all")


def clear_output(wait=False):
    with lock:
        pending.clear()
        send(kind="clear")


class Shown:
    """Substitutos simples para o IPython.display."""

    mime = "text/html"

    def __init__(self, data=None, *_, filename=None, url=None, **__):
        if filename is not None:
            with open(filename, "rb" if self.mime.startswith("image/p") else "r") as f:
                data = f.read()
        self.data = data if data is not None else url

    def _repr_mimebundle_(self, **_):
        return {self.mime: self.data, "text/plain": f"<{type(self).__name__}>"}


def image(data=None, *_, filename=None, **__):
    if isinstance(data, str):
        filename = data
    if filename is not None:
        with open(filename, "rb") as f:
            data = f.read()
    shown = Shown(data)
    shown.mime = "image/jpeg" if data[:2] == b"\xff\xd8" else "image/png"
    return shown


def plug_ipython():
    """`from IPython.display import display` funciona, com ou sem o IPython."""
    try:
        if importlib.util.find_spec("IPython") is not None:
            import IPython.display as real

            real.display, real.clear_output = display, clear_output
            return
    except Exception:
        pass
    package, module = types.ModuleType("IPython"), types.ModuleType("IPython.display")
    package.__path__, package.version_info = [], (9, 0, 0)
    package.__version__ = "9.0.0"
    package.get_ipython = lambda: None
    package.display = module
    module.display, module.clear_output, module.Image = display, clear_output, image
    for name, mime in [("HTML", "text/html"), ("Markdown", "text/markdown"), ("SVG", "image/svg+xml")]:
        setattr(module, name, type(name, (Shown,), {"mime": mime}))
    sys.modules["IPython"], sys.modules["IPython.display"] = package, module


def system(command):
    code = subprocess.call(command, shell=True, executable=os.environ.get("SHELL") or None)
    if code:
        print(f"[terminou com erro {code}]", file=sys.stderr)


def timed(run):
    start = time.perf_counter()
    try:
        return run()
    finally:
        print(f"levou {time.perf_counter() - start:.3f} s")


def magic(line):
    """Uma linha que só existe em notebook vira Python. `None`: não é o caso."""
    space = line[: len(line) - len(line.lstrip())]
    text = line.strip()
    python = f'"{sys.executable}" -m '
    if text.startswith("!"):
        text = text.lstrip("!").strip()
        if re.match(r"(pip3?|python3?)\b", text):
            tool, _, rest = text.partition(" ")
            text = (python + "pip " if tool.startswith("pip") else f'"{sys.executable}" ') + rest
        return f"{space}__latty__.system({text!r})"
    if not text.startswith("%"):
        return None
    name, _, rest = text.lstrip("%").partition(" ")
    rest = rest.strip()
    if name == "pip":
        return f"{space}__latty__.system({python + 'pip ' + rest!r})"
    if name == "cd":
        return f"{space}__import__('os').chdir(__import__('os').path.expanduser({rest or '~'!r}))"
    if name == "time" and rest:
        return f"{space}__latty__.timed(lambda: ({rest}))"
    if name in ("matplotlib", "config", "load_ext", "autoreload", "reload_ext"):
        return f"{space}pass"
    raise SyntaxError(f"o latty ainda não conhece o comando %{name}")


def parse(code, name):
    """O código e se é para contar o tempo dele todo."""
    first, _, rest = code.lstrip().partition("\n")
    clock = first.strip() in ("%%time", "%%timeit")
    if clock:
        code = rest
    elif first.startswith("%%"):
        kind = first[2:].split(" ")[0].strip()
        if kind in ("bash", "sh"):
            code = f"__latty__.system({rest!r})"
        elif kind == "writefile":
            code = f"open({first[11:].strip()!r}, 'w').write({rest!r}) and None"
        else:
            raise SyntaxError(f"o latty ainda não conhece o comando %%{kind}")
    try:
        return ast.parse(code, name), clock
    except SyntaxError:
        lines = code.split("\n")
        new = [magic(line) for line in lines]
        if not any(line is not None for line in new):
            raise
        code = "\n".join(a if b is None else b for a, b in zip(lines, new))
        return ast.parse(code, name), clock


loop = None


def evaluate(node, name, mode):
    global loop
    code = compile(node, name, mode, flags=ast.PyCF_ALLOW_TOP_LEVEL_AWAIT, dont_inherit=True)
    value = eval(code, space)
    if code.co_flags & 0x80:  # tem `await` solto
        import asyncio

        loop = loop or asyncio.new_event_loop()
        value = loop.run_until_complete(value)
    return value


def execute(code, name, count):
    tree, clock = parse(code, name)
    last = None
    quiet = code.rstrip().endswith(";")
    if tree.body and isinstance(tree.body[-1], ast.Expr):
        last = ast.Expression(tree.body.pop().value)

    def run():
        if tree.body:
            evaluate(tree, name, "exec")
        return evaluate(last, name, "eval") if last else None

    value = timed(run) if clock else run()
    # o gráfico já aparece sozinho: não repete se ele for o resultado
    if isinstance(value, Figure_types()) and Figure_types():
        plt = sys.modules.get("matplotlib.pyplot")
        quiet = quiet or (plt is not None and value.number in plt.get_fignums()) if hasattr(value, "number") else quiet
    if value is not None:
        space["_"] = value
        if not quiet:
            data, meta = bundle(value)
            flush()
            send(kind="result", data=data, metadata=meta, count=count)
    show_figures()


def failure(error):
    """O erro, sem as linhas que são do latty."""
    whole = traceback.TracebackException(type(error), error, error.__traceback__)
    seen = whole
    while seen is not None:
        ours = [f for f in seen.stack if f.filename not in (__file__, ast.__file__)]
        seen.stack = traceback.StackSummary.from_list(ours)
        seen = seen.__cause__ or seen.__context__
    return "".join(whole.format()).rstrip("\n").split("\n")


def no_input(prompt=""):
    raise RuntimeError("o notebook do latty ainda não aceita input(): ponha o valor direto no código")


def listen(todo):
    for line in asks:
        todo.put(json.loads(line))
    # o latty fechou
    os._exit(0)


def interrupt(*_):
    if running:
        raise KeyboardInterrupt


def main():
    global running, written
    import linecache

    signal.signal(signal.SIGINT, interrupt)
    pipes = [Pipe("stdout", 1), Pipe("stderr", 2)]
    sys.stdout, sys.stderr = Out("stdout", 1), Out("stderr", 2)
    builtins.display, builtins.input = display, no_input
    plug_ipython()
    todo = queue.Queue()
    threading.Thread(target=listen, args=(todo,), daemon=True).start()
    threading.Thread(target=tick, daemon=True).start()
    send(kind="ready", version=sys.version.split()[0])
    count = 0
    while True:
        ask = todo.get()
        count += 1
        written = 0
        code = ask["code"]
        name = f"<célula {count}>"
        # para o erro mostrar a linha do código
        linecache.cache[name] = (len(code), None, code.splitlines(True), name)
        send(kind="start", id=ask["id"], count=count)
        ok = False
        try:
            running = True
            execute(code, name, count)
            running = False
            ok = True
        except BaseException as error:
            running = False
            if isinstance(error, SystemExit):
                # exit() no meio da célula só para a célula
                ok = not error.code
            else:
                flush()
                send(
                    kind="error",
                    ename=type(error).__name__,
                    evalue=str(error),
                    traceback=failure(error),
                )
            error.__traceback__ = None
        for pipe in pipes:
            pipe.drain()
        flush()
        send(kind="done", id=ask["id"], ok=ok)


space = {"__name__": "__main__", "__builtins__": builtins, "__doc__": None}
if __name__ == "__main__":
    me = types.ModuleType("__latty__")
    me.system, me.timed = system, timed
    # o backend de gráficos e os comandos acham estas funções por aqui
    me.show_figures = show_figures
    sys.modules["__latty__"] = me
    space["__latty__"] = me
    user = types.ModuleType("__main__")
    user.__dict__.update(space)
    space = user.__dict__
    sys.modules["__main__"] = user
    # os módulos ao lado do notebook, e não os ao lado deste arquivo
    here = os.path.dirname(os.path.abspath(__file__))
    sys.path[:] = [""] + [p for p in sys.path if os.path.abspath(p or ".") != here] + [here]
    main()
