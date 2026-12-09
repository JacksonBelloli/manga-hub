import { Link, router } from '@inertiajs/react';
import { type FormEvent, useEffect, useState } from 'react';

import MangaCard from '../../components/MangaCard';
import MangaGrid, { MangaGridSkeleton } from '../../components/MangaGrid';
import StatePanel from '../../components/StatePanel';
import { PublicationStatusBadge } from '../../components/StatusBadge';
import AppLayout from '../../layouts/AppLayout';
import type { CatalogResults, SourceOption } from '../../types/manga';

interface Props {
    filters: {
        q: string;
        source: string | null;
        mode: string;
        page: number;
    };
    sources: SourceOption[];
    results: CatalogResults | null;
    providerError: string | null;
    searchError: string | null;
}

export default function CatalogIndex({ filters, sources, results, providerError, searchError }: Props) {
    const [query, setQuery] = useState(filters.q);
    const [source, setSource] = useState(filters.source ?? 'all');
    const [mode, setMode] = useState(filters.mode || 'popular');
    const [loading, setLoading] = useState(false);

    useEffect(() => {
        setQuery(filters.q);
        setSource(filters.source ?? 'all');
        setMode(filters.mode || 'popular');
    }, [filters.q, filters.source, filters.mode]);

    useEffect(() => {
        const offStart = router.on('start', (event) => {
            if (event.detail.visit.url.pathname === '/catalog') {
                setLoading(true);
            }
        });
        const offFinish = router.on('finish', () => {
            setLoading(false);
        });

        return () => {
            offStart();
            offFinish();
        };
    }, []);

    const selectedSourceMeta = sources.find((item) => item.externalId === source);

    function visitCatalog(next: { q?: string; source?: string; mode?: string; page?: number }) {
        const nextQuery = (next.q ?? query).trim();
        const nextSource = next.source ?? source;
        const nextMode = next.mode ?? mode;
        const nextPage = next.page ?? 1;

        const params: Record<string, string | number> = {};
        if (nextQuery) params.q = nextQuery;
        if (nextSource && nextSource !== 'all') params.source = nextSource;
        if (!nextQuery && nextSource !== 'all' && nextMode) params.mode = nextMode;
        if (nextPage > 1) params.page = nextPage;

        router.get('/catalog', params, { preserveState: true });
    }

    function handleSubmit(event: FormEvent) {
        event.preventDefault();
        visitCatalog({ page: 1 });
    }

    return (
        <AppLayout title="Explorar catálogo">
            <div className="flex flex-col gap-4">
                <section className="rounded-xl border border-zinc-800/90 bg-zinc-900/70 p-3 sm:p-4">
                    <form onSubmit={handleSubmit} className="flex flex-col gap-2.5 sm:flex-row sm:items-end">
                        <div className="flex flex-1 flex-col gap-1">
                            <label htmlFor="catalog-query" className="text-xs font-medium text-zinc-300">
                                Pesquisar mangá
                            </label>
                            <input
                                id="catalog-query"
                                type="search"
                                value={query}
                                onChange={(event) => setQuery(event.target.value)}
                                enterKeyHint="search"
                                placeholder="Ex.: One Piece, Vagabond, Berserk..."
                                className="rounded-lg border border-zinc-700 bg-zinc-950 px-3 py-2 text-sm text-white placeholder:text-zinc-500 focus:border-indigo-400 focus:outline-none"
                            />
                        </div>

                        <div className="flex flex-col gap-1 sm:w-56">
                            <label htmlFor="catalog-source" className="text-xs font-medium text-zinc-300">
                                Fonte
                            </label>
                            <select
                                id="catalog-source"
                                value={source}
                                onChange={(event) => {
                                    const nextSource = event.target.value;
                                    setSource(nextSource);
                                    if (nextSource !== 'all' || query.trim()) {
                                        visitCatalog({ source: nextSource, page: 1 });
                                    }
                                }}
                                className="rounded-lg border border-zinc-700 bg-zinc-950 px-3 py-2 text-sm text-white focus:border-indigo-400 focus:outline-none"
                            >
                                <option value="all">Todas as fontes habilitadas</option>
                                {sources.map((item) => (
                                    <option key={item.externalId} value={item.externalId}>
                                        {item.name} ({item.lang})
                                    </option>
                                ))}
                            </select>
                        </div>

                        {source !== 'all' && !query.trim() && (
                            <div className="flex flex-col gap-1 sm:w-36">
                                <label htmlFor="catalog-mode" className="text-xs font-medium text-zinc-300">
                                    Listagem
                                </label>
                                <select
                                    id="catalog-mode"
                                    value={mode}
                                    onChange={(event) => {
                                        const nextMode = event.target.value;
                                        setMode(nextMode);
                                        visitCatalog({ mode: nextMode, page: 1 });
                                    }}
                                    className="rounded-lg border border-zinc-700 bg-zinc-950 px-3 py-2 text-sm text-white focus:border-indigo-400 focus:outline-none"
                                >
                                    <option value="popular">Populares</option>
                                    {selectedSourceMeta?.supportsLatest && <option value="latest">Recentes</option>}
                                </select>
                            </div>
                        )}

                        <button
                            type="submit"
                            disabled={loading || Boolean(providerError)}
                            className="rounded-lg bg-indigo-500 px-4 py-2 text-sm font-medium text-white transition hover:bg-indigo-400 disabled:opacity-60"
                        >
                            {loading ? 'Buscando...' : 'Pesquisar'}
                        </button>
                    </form>
                </section>

                {providerError && (
                    <StatePanel
                        tone="error"
                        title="Servidor de fontes indisponível"
                        description={providerError}
                        action={
                            <Link
                                href="/sources"
                                className="rounded-lg border border-rose-400/40 bg-rose-500/20 px-3.5 py-1.5 text-xs font-medium text-rose-100 hover:bg-rose-500/30"
                            >
                                Verificar status das fontes
                            </Link>
                        }
                    />
                )}

                {!providerError && searchError && (
                    <StatePanel
                        tone="error"
                        title="Falha ao consultar a fonte"
                        description={searchError}
                        action={
                            <button
                                type="button"
                                onClick={() => visitCatalog({ page: filters.page })}
                                className="rounded-lg border border-rose-400/40 bg-rose-500/20 px-3.5 py-1.5 text-xs font-medium text-rose-100 hover:bg-rose-500/30"
                            >
                                Tentar novamente
                            </button>
                        }
                    />
                )}

                {loading && <MangaGridSkeleton />}

                {!loading && !providerError && !searchError && results && (
                    <>
                        {results.failures.length > 0 && (
                            <div
                                role="status"
                                className="rounded-lg border border-amber-500/30 bg-amber-500/10 px-3.5 py-2.5 text-xs text-amber-200"
                            >
                                <p className="font-medium">
                                    Algumas fontes falharam durante a pesquisa ({results.failures.length} de{' '}
                                    {results.searchedSourceCount}):
                                </p>
                                <ul className="mt-1 list-disc pl-4 opacity-90">
                                    {results.failures.map((failure) => (
                                        <li key={failure.source_external_id}>
                                            Fonte {failure.source_external_id}: {failure.reason}
                                        </li>
                                    ))}
                                </ul>
                            </div>
                        )}

                        {results.truncatedSources && (
                            <p className="text-xs text-zinc-400">
                                A busca global consultou as primeiras {results.searchedSourceCount} fontes habilitadas
                                para preservar o desempenho. Você pode escolher uma fonte específica ou ajustar as
                                fontes ativas em{' '}
                                <Link href="/sources" className="text-indigo-400 hover:underline">
                                    Fontes
                                </Link>
                                .
                            </p>
                        )}

                        {results.items.length === 0 ? (
                            <StatePanel
                                title="Nenhum resultado encontrado"
                                description="Tente outro termo de busca ou selecione outra fonte disponível."
                            />
                        ) : (
                            <>
                                <div className="flex items-center justify-between text-xs text-zinc-400">
                                    <span>
                                        {results.items.length} {results.items.length === 1 ? 'obra' : 'obras'} na página{' '}
                                        {results.page}
                                    </span>
                                </div>

                                <MangaGrid>
                                    {results.items.map((item, index) => (
                                        <MangaCard
                                            key={`${item.sourceExternalId}-${item.remoteId}`}
                                            href={`/mangas/${item.remoteId}`}
                                            title={item.title}
                                            coverUrl={item.coverUrl}
                                            sourceName={item.sourceName}
                                            priority={index < 2}
                                            subtitle={item.author ?? item.description}
                                            topLeftBadge={
                                                item.inLibrary ? (
                                                    <span className="rounded bg-indigo-500 px-1.5 py-0.5 text-[10px] font-semibold text-white shadow">
                                                        Na biblioteca
                                                    </span>
                                                ) : undefined
                                            }
                                            badge={
                                                item.status !== 'unknown' ? (
                                                    <PublicationStatusBadge status={item.status} />
                                                ) : undefined
                                            }
                                        />
                                    ))}
                                </MangaGrid>

                                {(results.page > 1 || results.hasNextPage) && (
                                    <nav
                                        aria-label="Paginação do catálogo"
                                        className="flex items-center justify-center gap-3 pt-2"
                                    >
                                        <button
                                            type="button"
                                            disabled={results.page <= 1}
                                            onClick={() => visitCatalog({ page: Math.max(1, results.page - 1) })}
                                            className="rounded-lg border border-zinc-800 bg-zinc-900 px-3.5 py-1.5 text-xs font-medium text-zinc-200 transition hover:border-zinc-700 disabled:opacity-40"
                                        >
                                            Página anterior
                                        </button>

                                        <span className="text-xs text-zinc-400">Página {results.page}</span>

                                        <button
                                            type="button"
                                            disabled={!results.hasNextPage}
                                            onClick={() => visitCatalog({ page: results.page + 1 })}
                                            className="rounded-lg border border-zinc-800 bg-zinc-900 px-3.5 py-1.5 text-xs font-medium text-zinc-200 transition hover:border-zinc-700 disabled:opacity-40"
                                        >
                                            Próxima página
                                        </button>
                                    </nav>
                                )}
                            </>
                        )}
                    </>
                )}

                {!loading && !providerError && !searchError && !results && (
                    <StatePanel
                        title="Pesquise por título ou escolha uma fonte"
                        description={
                            sources.length > 0
                                ? 'Digite o nome de uma obra acima ou selecione uma fonte abaixo para navegar pelos populares.'
                                : 'Nenhuma fonte encontrada no Suwayomi. Instale extensões no Suwayomi e atualize a lista.'
                        }
                        action={
                            sources.length > 0 ? (
                                <div className="flex flex-wrap justify-center gap-2">
                                    {sources.slice(0, 8).map((item) => (
                                        <button
                                            key={item.externalId}
                                            type="button"
                                            onClick={() => {
                                                setSource(item.externalId);
                                                visitCatalog({
                                                    source: item.externalId,
                                                    q: '',
                                                    mode: 'popular',
                                                    page: 1,
                                                });
                                            }}
                                            className="rounded-full border border-zinc-700 bg-zinc-800 px-3 py-1 text-xs font-medium text-zinc-200 transition hover:border-indigo-400 hover:text-white"
                                        >
                                            {item.name} ({item.lang})
                                        </button>
                                    ))}
                                </div>
                            ) : (
                                <Link
                                    href="/sources"
                                    className="rounded-lg bg-indigo-500 px-4 py-2 text-xs font-medium text-white hover:bg-indigo-400"
                                >
                                    Gerenciar fontes
                                </Link>
                            )
                        }
                    />
                )}
            </div>
        </AppLayout>
    );
}
