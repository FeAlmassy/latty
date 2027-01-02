# Junta os quadros de target/filme no filme do README. Antes: cargo test -p latty filme -- --ignored
# Uso, na pasta do latty: python3 assets/logo/filme.py assets/latty-filme.webp   (pede o webp, do brew)
import hashlib, pathlib, subprocess, sys, tempfile

LARGURA, PASSO, FIM = 1600, 40, 1500  # pontos, e milissegundos: o menor tempo entre quadros, e a pausa no fim
RAPIDEZ = 1.3  # gravar é mais lento que usar
quadros = []
for f in sorted(pathlib.Path("target/filme").glob("*.png")):
    at, marca = round(int(f.stem) / RAPIDEZ), hashlib.md5(f.read_bytes()).digest()
    if quadros and (marca == quadros[-1][2] or at - quadros[-1][0] < PASSO):
        # igual ao anterior, ou perto demais: se a tela mudou, fica o mais novo no mesmo instante
        if marca != quadros[-1][2]:
            quadros[-1] = (quadros[-1][0], f, marca)
        continue
    quadros.append((at, f, marca))
ultimo = round(int(pathlib.Path("target/filme/fim.txt").read_text()) / RAPIDEZ)
with tempfile.TemporaryDirectory() as pasta:
    subprocess.run(["sips", "--resampleWidth", str(LARGURA), *[str(q[1]) for q in quadros], "--out", pasta],
                   check=True, stdout=subprocess.DEVNULL)
    tempos = [q[0] for q in quadros] + [ultimo + FIM]
    args = ["img2webp", "-loop", "0", "-min_size", "-near_lossless", "60"]
    for (at, f, _), depois in zip(quadros, tempos[1:]):
        args += ["-lossless", "-q", "75", "-m", "4", "-d", str(depois - at), f"{pasta}/{f.name}"]
    subprocess.run([*args, "-o", sys.argv[1]], check=True)
print(len(quadros), "quadros,", tempos[-1] / 1000, "s,", pathlib.Path(sys.argv[1]).stat().st_size // 1024, "KB")
