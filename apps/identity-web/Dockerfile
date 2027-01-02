# The static files of identity-web behind Caddy (ADR-006). The context is the
# root of the repository, because the gateway is configured in docker/caddy:
#
#   docker build -f apps/identity-web/Dockerfile .
FROM node:26-alpine AS build
WORKDIR /app
RUN npm install --global pnpm@12.31.0
COPY apps/identity-web/package.json apps/identity-web/pnpm-lock.yaml apps/identity-web/pnpm-workspace.yaml ./
RUN pnpm install --frozen-lockfile
COPY apps/identity-web ./
RUN pnpm build

FROM caddy:2.11-alpine
COPY docker/caddy /etc/caddy
COPY --from=build /app/dist /srv/identity-web
# The gateway of Render (ADR-007); docker-compose.yaml runs the local one.
CMD ["caddy", "run", "--config", "/etc/caddy/render.caddy", "--adapter", "caddyfile"]
