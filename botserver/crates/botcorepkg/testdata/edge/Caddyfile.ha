{
	email ops@example.org
	admin off
	grace_period 10s
}

# Edge HA (#3164): every site lists all live replicas, retries a refused
# connection, and ejects a replica from an active probe plus 5xx. /login and
# /signup answer only on the login host; every other site redirects there.

(common) {
	encode zstd gzip
	header {
		Strict-Transport-Security "max-age=63072000; includeSubDomains"
		X-Content-Type-Options "nosniff"
		X-Frame-Options "SAMEORIGIN"
		Referrer-Policy "strict-origin-when-cross-origin"
		-Server
	}
}

system.example.org {
	import common
	request_body {
		max_size 25MB
	}
	@edge_ha_admin_blocked {
		path /api/admin/* /admin/*
		not remote_ip 10.0.0.0/8 172.16.0.0/12 192.168.0.0/16
	}
	respond @edge_ha_admin_blocked 403
	@edge_ha_auth_paths path /login /login/* /signup /signup/*
	redir @edge_ha_auth_paths https://login.example.org{uri} 308
	reverse_proxy 192.0.2.20:8080 192.0.2.21:8080 {
		lb_policy first
		lb_try_duration 5s
		lb_try_interval 250ms
		health_uri /health
		health_interval 5s
		health_timeout 2s
		health_status 2xx
		max_fails 2
		fail_duration 30s
		unhealthy_status 500 502 503 504
		flush_interval -1
		transport http {
			dial_timeout 2s
			response_header_timeout 10s
			keepalive 30s
		}
	}
}

chat.example.org {
	import common
	request_body {
		max_size 25MB
	}
	@edge_ha_admin_blocked {
		path /api/admin/* /admin/*
		not remote_ip 10.0.0.0/8 172.16.0.0/12 192.168.0.0/16
	}
	respond @edge_ha_admin_blocked 403
	@edge_ha_auth_paths path /login /login/* /signup /signup/*
	redir @edge_ha_auth_paths https://login.example.org{uri} 308
	# botserver: the API, the WebSocket, and the two paths a monitor probes.
	@gb_chat_botserver path /api/* /ws /ws/* /ready /health
	handle @gb_chat_botserver {
		reverse_proxy 192.0.2.20:8080 192.0.2.21:8080 {
			lb_policy first
			lb_try_duration 5s
			lb_try_interval 250ms
			health_uri /health
			health_interval 5s
			health_timeout 2s
			health_status 2xx
			max_fails 2
			fail_duration 30s
			unhealthy_status 500 502 503 504
			flush_interval -1
			transport http {
				dial_timeout 2s
				response_header_timeout 10s
				keepalive 30s
			}
		}
	}
	# the suite UI: pages, assets, the chat shell. Everything botserver did not take.
	handle {
		reverse_proxy 192.0.2.20:3000 192.0.2.21:3000 {
			lb_policy first
			lb_try_duration 5s
			lb_try_interval 250ms
			health_uri /health
			health_interval 5s
			health_timeout 2s
			health_status 2xx
			max_fails 2
			fail_duration 30s
			unhealthy_status 500 502 503 504
			flush_interval -1
			transport http {
				dial_timeout 2s
				response_header_timeout 10s
				keepalive 30s
			}
		}
	}
}

login.example.org {
	import common
	request_body {
		max_size 25MB
	}
	@edge_ha_admin_blocked {
		path /api/admin/* /admin/*
		not remote_ip 10.0.0.0/8 172.16.0.0/12 192.168.0.0/16
	}
	respond @edge_ha_admin_blocked 403
	reverse_proxy 192.0.2.30:5000 {
		lb_policy first
		lb_try_duration 5s
		lb_try_interval 250ms
		health_uri /health
		health_interval 5s
		health_timeout 2s
		health_status 2xx
		max_fails 2
		fail_duration 30s
		unhealthy_status 500 502 503 504
		flush_interval -1
		transport http {
			dial_timeout 2s
			response_header_timeout 10s
			keepalive 30s
		}
	}
}

alm.example.org {
	import common
	request_body {
		max_size 25MB
	}
	@edge_ha_admin_blocked {
		path /api/admin/* /admin/*
		not remote_ip 10.0.0.0/8 172.16.0.0/12 192.168.0.0/16
	}
	respond @edge_ha_admin_blocked 403
	@edge_ha_auth_paths path /login /login/* /signup /signup/*
	redir @edge_ha_auth_paths https://login.example.org{uri} 308
	reverse_proxy 192.0.2.40:4747 {
		lb_policy first
		lb_try_duration 5s
		lb_try_interval 250ms
		health_uri /api/healthz
		health_interval 5s
		health_timeout 2s
		health_status 2xx
		max_fails 2
		fail_duration 30s
		unhealthy_status 500 502 503 504
		flush_interval -1
		transport http {
			dial_timeout 2s
			response_header_timeout 10s
			keepalive 30s
		}
	}
}

