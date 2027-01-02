# The static files of identity-web behind Caddy (ADR-006). The Caddyfile is
# mounted: it also routes to the engine.
FROM node:26-alpine AS build
WORKDIR /app
RUN npm install --global pnpm@12.31.0
COPY package.json pnpm-lock.yaml pnpm-workspace.yaml ./
RUN pnpm install --frozen-lockfile
COPY . .
RUN pnpm build

FROM caddy:2.11-alpine
COPY --from=build /app/dist /srv/identity-web
