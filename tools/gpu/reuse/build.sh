set -eu
. tools/gpu/windows-env.sh
export CARGO_TARGET_DIR=$PWD/target/reuse/build
cd target/reuse/lab
cargo build --target x86_64-pc-windows-gnu --release --offline --locked --no-default-features --features asase --bin asase --message-format=json > ../build.jsonl
headers=$(python3 -I -S -B -c '
import json,sys
path,=[r["out_dir"] for r in map(json.loads,sys.stdin) if r["reason"]=="build-script-executed" and "#igarape@" in r["package_id"]]
print(path)' < ../build.jsonl)
python3 -I -S -B tools/gpu/reflection-source.py .. "$headers" underwater
echo "$headers" > ../headers.txt
