#!/usr/bin/env bash
# ─────────────────────────────────────────────────────────────────────────────
# SHRIKE — Phase 4 Server Setup Script
# Ubuntu 22.04 LTS, 16-core dedicated server, 64GB RAM, 2TB NVMe RAID-0
# Run once as root on a fresh machine.
# ─────────────────────────────────────────────────────────────────────────────
set -euo pipefail

echo "=== SHRIKE Phase 4 Server Setup ==="

# ── System update ─────────────────────────────────────────────────────────────
apt-get update && apt-get upgrade -y

# ── Low-latency kernel ────────────────────────────────────────────────────────
apt-get install -y linux-lowlatency linux-headers-lowlatency

# ── Build dependencies ────────────────────────────────────────────────────────
apt-get install -y \
    build-essential pkg-config libssl-dev \
    curl git clang llvm \
    cpufrequtils tuned \
    numactl hwloc

# ── Rust toolchain ────────────────────────────────────────────────────────────
if ! command -v rustup &>/dev/null; then
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain stable
    source "$HOME/.cargo/env"
fi
rustup update stable

# ── CPU performance mode ──────────────────────────────────────────────────────
for cpu in /sys/devices/system/cpu/cpu*/cpufreq/scaling_governor; do
    echo performance > "$cpu" 2>/dev/null || true
done
# Persist via tuned
systemctl enable --now tuned
tuned-adm profile latency-performance

# ── Isolate cores 4-7 for shrike (persistent via GRUB) ───────────────────────
GRUB_CFG=/etc/default/grub
if ! grep -q "isolcpus" "$GRUB_CFG"; then
    sed -i 's/GRUB_CMDLINE_LINUX_DEFAULT="\(.*\)"/GRUB_CMDLINE_LINUX_DEFAULT="\1 isolcpus=4-7 nohz_full=4-7 rcu_nocbs=4-7 intel_pstate=disable processor.max_cstate=1 idle=poll"/' "$GRUB_CFG"
    update-grub
    echo "GRUB updated — reboot required to activate CPU isolation"
fi

# ── Disable transparent hugepages (reduces latency jitter) ───────────────────
echo never > /sys/kernel/mm/transparent_hugepage/enabled
echo never > /sys/kernel/mm/transparent_hugepage/defrag
cat >> /etc/rc.local << 'RC'
echo never > /sys/kernel/mm/transparent_hugepage/enabled
echo never > /sys/kernel/mm/transparent_hugepage/defrag
RC

# ── Network tuning ────────────────────────────────────────────────────────────
cat >> /etc/sysctl.d/99-shrike.conf << 'SYSCTL'
# Shrike network/memory tuning
net.core.rmem_max = 134217728
net.core.wmem_max = 134217728
net.ipv4.tcp_rmem = 4096 87380 134217728
net.ipv4.tcp_wmem = 4096 65536 134217728
net.core.netdev_max_backlog = 5000
net.ipv4.tcp_fastopen = 3
vm.swappiness = 0
vm.dirty_ratio = 5
vm.dirty_background_ratio = 2
SYSCTL
sysctl -p /etc/sysctl.d/99-shrike.conf

# ── RT scheduling permissions ─────────────────────────────────────────────────
cat > /etc/security/limits.d/shrike.conf << 'LIMITS'
shrike  soft  rtprio  99
shrike  hard  rtprio  99
shrike  soft  memlock unlimited
shrike  hard  memlock unlimited
shrike  soft  nofile  1048576
shrike  hard  nofile  1048576
LIMITS

# ── Create shrike user ────────────────────────────────────────────────────────
if ! id shrike &>/dev/null; then
    useradd -r -m -d /opt/shrike -s /bin/bash shrike
fi
mkdir -p /opt/shrike/{bin,data,logs}
chown -R shrike:shrike /opt/shrike

# ── IRQ affinity: keep interrupts off bot cores ───────────────────────────────
cat > /opt/shrike/irq-affinity.sh << 'IRQ'
#!/bin/bash
# Move all IRQs to cores 0-3; leave 4-7 interrupt-free for shrike
for irq in /proc/irq/*/smp_affinity; do
    echo "f" > "$irq" 2>/dev/null || true   # cores 0-3 only (bitmask 0x0f)
done
IRQ
chmod +x /opt/shrike/irq-affinity.sh

# Add to cron — re-apply after reboots
echo "@reboot root /opt/shrike/irq-affinity.sh" >> /etc/crontab

echo ""
echo "=== Phase 4 setup complete ==="
echo "Next steps:"
echo "  1. Reboot to activate low-latency kernel + CPU isolation"
echo "  2. Copy shrike-bot binary to /opt/shrike/bin/"
echo "  3. Copy .env to /opt/shrike/.env"
echo "  4. systemctl enable --now shrike-bot"
