set -u
echo "=== spec summary ==="
grep -E '^(cdiVersion|kind):|name:|containerPath|hostPath|major|minor|type:|env' ~/axiom-gpu/cdi/nvidia.yaml | head -40
echo "=== spec target paths (containerPath sample) ==="
grep -E 'containerPath:' ~/axiom-gpu/cdi/nvidia.yaml | sort -u | head -25
echo "=== device nodes ==="
grep -B2 -A4 'deviceNodes:' ~/axiom-gpu/cdi/nvidia.yaml | head -20
