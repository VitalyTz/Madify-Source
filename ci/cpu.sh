#!/bin/sh
# Mesin JavaScript WebKit harus jalan di CPU tanpa SSE4.1 (Atom N455). "Conroe" di QEMU: SSSE3, tanpa SSE4.1 dan AVX.
JSC=$(find /usr/lib /usr/bin -name jsc | head -1)
D=$(mktemp -d)
cat > "$D/js.js" <<'J'
let s = 0;
const f = (x, i) => Math.floor(x) + Math.ceil(x) + Math.round(x) + Math.trunc(x) + (i % 7) + Math.fround(x);
for (let i = 0; i < 300000; i++) s += f(i / 3.7, i);
const a = new Float32Array(4096).map((_, i) => Math.floor(i / 1.5));
const t = "abc 123 déf ".repeat(500).replace(/\d+/g, m => m * 2).length;
if (!(s > 0 && a[3] === 2 && t > 0)) throw new Error("salah hitung");
J
cat > "$D/wasm.js" <<'J'
const m = new WebAssembly.Module(new Uint8Array([0,97,115,109,1,0,0,0,1,6,1,96,1,125,1,125,3,2,1,0,7,5,1,1,99,0,0,10,7,1,5,0,32,0,0x8d,11]));
const c = new WebAssembly.Instance(m).exports.c;
for (let i = 0; i < 100; i++) if (c(1.25) !== 2) throw new Error("salah hitung");
J
run() { timeout ${T:-240} env $1 qemu-x86_64 -cpu Conroe "$JSC" "$D/$2" > "$D/log" 2>&1; }
note() { echo "::notice title=cpu::$1"; }
note "WebKit $(dpkg-query -W -f='${Version}' libjavascriptcoregtk-bin)"
T=60 run JSC_useWasm=1 wasm.js; note "WebAssembly nyala: exit $? $(tail -c 200 "$D/log" | tr '\n' ' ')"
run JSC_useWasm=0 js.js; code=$?
note "JavaScript, WebAssembly mati: exit $code $(tail -c 200 "$D/log" | tr '\n' ' ')"
exit $code
