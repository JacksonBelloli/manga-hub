# MangaHub

Gerenciador pessoal de mangás self-hosted inspirado em **Kotatsu** e **Mihon**, construído com **Laravel Rust (`0.1.5`)**, **PostgreSQL**, **Inertia v3 + React 19 + Tailwind CSS v4** e **Suwayomi Server** como mecanismo externo de fontes, com leitor web integrado, gerenciador de downloads em **CBZ** e catálogo **OPDS 1.2** pronto para **KOReader** no Kindle.

## Funcionalidades

### Fase 1 — Descoberta e Biblioteca
- **Autenticação por sessão:** login (`/login`) com rate limiting (5 tentativas/min), logout (`/logout`) com limpeza/criptografia de histórico Inertia e cadastro (`/register`) controlável via `MANGAHUB_ALLOW_REGISTRATION`.
- **Catálogo e pesquisa (`/catalog`):** busca por título em fonte específica (com paginação `page` / `hasNextPage` e listagem de populares/recentes) ou em múltiplas fontes habilitadas (concorrência limitada e tolerância a falhas parciais).
- **Detalhes do mangá (`/mangas/{remote_id}`):** capa em alta prioridade, metadados completos, gêneros, status, controles da biblioteca pessoal e lista de capítulos carregada de forma assíncrona (`inertia::defer`).
- **Biblioteca pessoal (`/`):** grid responsivo orientado a capas, filtros por estado de acompanhamento (`Lendo`, `Planejo ler`, `Concluído`, `Em pausa`, `Abandonado`) e por texto, atualização rápida de status e remoção preservando metadados.
- **Fontes e extensões (`/sources`):** verificação de disponibilidade do provedor, listagem de extensões instaladas e ativação/desativação de fontes para a busca global.
- **Proxy de capas (`/covers/{remote_id}`):** streaming HTTP direto do Suwayomi com validação numérica anti-SSRF, allow-list de MIME de imagem, `X-Content-Type-Options: nosniff`, `Content-Security-Policy` e cache HTTP.

### Fase 2 — Leitura Online, Downloads, CBZ e OPDS (KOReader)
- **Leitor web (`/mangas/{remote_id}/chapters/{chapter_remote_id}`):**
  - Modos **Vertical** (rolagem contínua com carregamento progressivo/lazy) e **Horizontal** (uma página por vez com atalhos de teclado e toque).
  - Modos de ajuste (**Ajustar à largura**, **Ajustar à altura**, **Original**), centralização, indicador de progresso no capítulo e navegação entre capítulo anterior/próximo.
  - Proxy de páginas (`/mangas/{remote_id}/chapters/{chapter_remote_id}/pages/{page_index}`) com cache da lista de páginas escopado por `(provider, source_external_id, manga_remote_id, chapter_remote_id)`, validação de pertencimento obra/capítulo e proteção anti-SSRF.
- **Gerenciador de downloads (`/downloads`) e fila PostgreSQL:**
  - Seleção individual ou em lote na página do mangá, deduplicação de downloads ativos/concluídos e cota de armazenamento (`MANGAHUB_MAX_STORAGE_MB`).
  - Execução assíncrona via `laravel::queue` sobre PostgreSQL (sem Redis), lock atômico por capítulo, concorrência configurável (`MANGAHUB_DOWNLOAD_CONCURRENCY`), retry exponencial por página, validação de magic bytes (`JPEG`, `PNG`, `WebP`, `GIF`, `AVIF`) e cancelamento/retentativa/exclusão pela UI.
  - Recuperação automática de downloads travados e limpeza de diretórios/arquivos temporários órfãos via `downloads:recover` (agendado a cada 15 minutos).
  - Artefatos compartilhados por capítulo (`UNIQUE(chapter_id)`): um único CBZ acessível por todos os usuários autorizados que possuam a obra na biblioteca.
- **Empacotamento CBZ em streaming (`CbzBuilder`):**
  - Escrita com buffer fixo de **64 KiB** em `CompressionMethod::Stored` (sem recompressão de imagens), nomes ordenados com zero-padding (`0001.jpg`, `0002.png`...), inclusão de `ComicInfo.xml` e validação de integridade/CRC pós-escrita antes do `rename` atômico para `{MANGAHUB_STORAGE_PATH}/{manga_id}/chapters/chapter-{chapter_id}.cbz`.
- **Servidor OPDS 1.2 dinâmico (`/opds`) e credenciais dedicadas (`/settings/opds`):**
  - Feeds Atom XML OPDS 1.2 compatíveis com **KOReader**: raiz (`/opds`), OpenSearch (`/opds/opensearch.xml` e `/opds/search?q=...`), biblioteca completa paginada (`/opds/library`), **Novos capítulos (`/opds/releases`, `/opds/releases/all` e `/opds/releases/mangas/{manga}`)**, prontos para leitura (`/opds/recent`), capítulos dinâmicos paginados do mais recente ao mais antigo (`/opds/mangas/{manga}`), capas autenticadas (`/opds/covers/{manga}`) e aquisição **sob demanda** com deduplicação e streaming HTTP Range (`/opds/mangas/{manga}/chapters/{chapter}.cbz` e `/opds/chapters/{download}.cbz`, MIME `application/vnd.comicbook+zip`).
  - Autenticação HTTP Basic Auth via **credenciais OPDS dedicadas** (independentes da senha principal da conta), com rate limiting de falhas e **HTTPS obrigatório em produção**.
- **Módulo de Releases e Acompanhamento (`/releases`):**
  - Acompanhamento automático padrão para todos os mangás da biblioteca (com ativação/desativação individual via `PATCH /library/{library_entry}/tracking`), sem exibir capítulos antigos antes da definição manual do **marco inicial** (`all_current`, `from_beginning`, capítulo específico ou último adquirido).
  - Verificação periódica configurável a cada **60 minutos** (`MANGAHUB_RELEASES_ENABLED`, `MANGAHUB_RELEASES_CHECK_INTERVAL_MINUTES`, `MANGAHUB_RELEASES_UPDATE_CONCURRENCY`, `MANGAHUB_RELEASES_MAX_STAGGER_SECONDS`) na fila dedicada `updates`, com deduplicação por mangá compartilhado entre usuários, escalonamento (jitter), backoff exponencial em falhas e preservação dos capítulos conhecidos quando uma fonte está indisponível.
  - Histórico individual de aquisições (`user_chapter_downloads`) registrado apenas na entrega concluída ao usuário autenticado (OPDS ou `/downloads/{chapter_download}/file`), independente do CBZ compartilhado e preservado mesmo após remoção do arquivo, com restauração manual via `POST /releases/chapters/{chapter}/restore`.
  - Atualização manual sob demanda para toda a biblioteca (`POST /releases/refresh`) ou um mangá específico (`POST /releases/mangas/{manga}/refresh`) com rate limiting.

## Arquitetura

```text
MangaHub (Web / Leitor / Downloads / OPDS 1.2)
  ├── CatalogProvider → SuwayomiProvider (GraphQL /api/graphql + proxy streaming)
  ├── PostgreSQL (users, sources, mangas, library_entries, chapters, chapter_downloads, opds_credentials, jobs, cache)
  ├── DownloadManager + DownloadChapterJob (fila PostgreSQL, lock por capítulo, magic-byte validator)
  ├── CbzBuilder (streaming 64 KiB, Stored ZIP + ComicInfo.xml, validação + rename atômico)
  └── OPDS 1.2 Server (HTTP Basic Auth dedicado + HTTPS em produção) → KOReader (Kindle)
```

Estrutura de armazenamento local:

```text
storage/
└── app/
    └── mangas/
        ├── tmp/
        │   └── download-{id}/       # temporário durante o download (limpo ao concluir/falhar)
        └── {manga_id}/
            └── chapters/
                └── chapter-{chapter_id}.cbz
```

## Pré-requisitos

- **Rust** (`1.99+`, conforme `Cargo.toml`)
- **Node.js** `22+` / `24+` e `npm`
- **Docker** e **Docker Compose**

## Instalação e execução local

1. **Preparar variáveis de ambiente:**

   ```bash
   cp .env.example .env
   cargo run -- key:generate
   ```

2. **Subir PostgreSQL e Suwayomi Server:**

   ```bash
   docker compose up -d
   docker compose ps
   ```

   No ambiente local:
   - PostgreSQL: `127.0.0.1:5433` (evita conflito com PostgreSQL local na `5432`).
   - Suwayomi Server: `http://127.0.0.1:4567` (API GraphQL em `/api/graphql`).

3. **Instalar dependências do frontend e aplicar migrations:**

   ```bash
   npm install
   cargo run -- migrate
   ```

4. **Executar servidor web, worker de filas e scheduler:**

   ```bash
   # Terminal 1: servidor Laravel Rust + Vite
   npm run dev

   # Terminal 2: worker de downloads e atualizações de releases (fila PostgreSQL)
   cargo run -- queue:work --queue=downloads,updates,default --concurrency=2

   # Terminal 3: scheduler (dispara verificação de releases e downloads:recover)
   cargo run -- schedule:work
   ```

   Acesse `http://localhost:8000`. Crie sua conta em `/register` enquanto `MANGAHUB_ALLOW_REGISTRATION=true` e depois defina `MANGAHUB_ALLOW_REGISTRATION=false` no `.env` para travar novos cadastros mantendo `/login` e `/logout` ativos.

   Para verificar manualmente os releases elegíveis ou recuperar downloads interrompidos:

   ```bash
   cargo run -- releases:check
   cargo run -- downloads:recover
   ```

## Configurando extensões no Suwayomi Server

O Suwayomi não traz repositórios de extensões pré-instalados por padrão:

1. Abra `http://127.0.0.1:4567`.
2. Em **Settings → Browse → Extension Repositories**, adicione um repositório compatível com Mihon/Tachiyomi.
3. Em **Browse → Extensions**, instale as extensões desejadas.
4. No MangaHub, abra `/sources` e clique em **Atualizar** para sincronizar as fontes.

## Conectando o KOReader (Kindle) via OPDS

1. No MangaHub, abra **OPDS** (`/settings/opds`) e gere uma **credencial OPDS dedicada** (a senha gerada é exibida apenas uma vez e nunca compartilha a senha principal da conta).
2. Certifique-se de que os mangás desejados estão na sua biblioteca (`/`) e que o worker de downloads (`queue:work`) está ativo.
3. No KOReader:
   - Abra o menu superior → **Busca (lupa)** → **Catálogo OPDS** → **+**.
   - Informe a URL do catálogo (ex.: `https://seu-dominio.com/opds` em produção ou `http://<ip-local>:8000/opds` em rede local).
   - Informe o **usuário OPDS** e a **senha OPDS** gerados em `/settings/opds`.
4. Navegue por **Minha Biblioteca** (ou use a busca OPDS), abra qualquer mangá, navegue pelas páginas de capítulos e solicite capítulos individuais ou via **Lista de downloads** — os arquivos `.cbz` são gerados **sob demanda** e reutilizados em solicitações futuras.

## Testes e verificações

```bash
# Backend Rust (suíte completa offline com mocks; requer PostgreSQL do Compose)
cargo check --all-targets
cargo test

# (Opcional) Smoke test ao vivo contra o container Suwayomi em execução
cargo test --test suwayomi_client -- --ignored

# Frontend (formatação/lint Vite Plus, TypeScript e build de produção)
npm run check
npm run types:check
npm run build
```

## Implantação em VPS (Ubuntu · 2 GB RAM · Docker)

O [docker-compose.yml](docker-compose.yml) usa orçamento conservador de memória (sem Redis):
- `postgres`: 256 MB
- `suwayomi`: 768 MB (`-Xmx512m -Xms128m`)
- `app`: 256 MB (`INERTIA_SSR=false`)
- `worker`: 192 MB (`queue:work --queue=downloads,updates,default --concurrency=2`)
- `scheduler`: 96 MB (`schedule:work`, ou use `schedule:run` via cron a cada minuto)

Configure o `.env` de produção com `APP_ENV=production`, `APP_DEBUG=false`, `APP_URL=https://seu-dominio.com`, `APP_KEY`, senhas fortes e `MANGAHUB_TRUSTED_PROXIES=127.0.0.1,::1,172.16.0.0/12` (para que o proxy reverso Caddy/Nginx encaminhe `X-Forwarded-Proto: https` e o IP real do cliente com segurança):

```bash
# Subir stack completa de produção (app + worker + postgres + suwayomi)
docker compose --profile production up -d --build

# Aplicar migrations no container da aplicação
docker compose --profile production exec app ./manga-hub migrate --force
```

As portas ficam expostas apenas em `127.0.0.1`, prontas para operar atrás de Caddy ou Nginx com TLS obrigatório. O volume `app_storage` (`/app/storage`) isola os arquivos CBZ e pode ser apontado facilmente para outro volume/disco no futuro.
