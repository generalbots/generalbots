# Caddy edge topology and failover status
scale-infra-edge-title = Caddy 边缘拓扑
scale-infra-edge-help = 根据当前有效的角色分配生成考虑排空状态的 Caddyfile。请求以轮询方式分发到上游，不保持会话固定，并探测就绪端点。
scale-infra-edge-ready = 边缘拓扑已生成
scale-infra-edge-render = 生成 Caddyfile
scale-infra-edge-ha = 具备多副本故障转移余量
scale-infra-edge-single = 当前只有一个副本：请添加另一台 gateway/realtime 机器以支持故障转移
