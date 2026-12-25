import { Link, router } from '@inertiajs/react';
import { type FormEvent, useState } from 'react';

import MangaCard from '../../components/MangaCard';
import MangaGrid from '../../components/MangaGrid';
import StatePanel from '../../components/StatePanel';
import { TrackingStatusBadge } from '../../components/StatusBadge';
import AppLayout from '../../layouts/AppLayout';
import { TRACKING_STATUS_OPTIONS, type LibraryItem, type StatusCounts, type TrackingStatus } from '../../types/manga';

interface Props {
    items: LibraryItem[];
    counts: StatusCounts;
    filters: {
        status: TrackingStatus | null;
        q: string;
    };
}

function formatDate(iso: string | null): string | null {
    if (!iso) return null;
    const parsed = new Date(iso);
    if (Number.isNaN(parsed.getTime())) return null;

    return new Intl.DateTimeFormat('pt-BR', {
        day: '2-digit',
        month: 'short',
        year: 'numeric',
    }).format(parsed);
}

export default function LibraryIndex({ items, counts, filters }: Props) {
    const [query, setQuery] = useState(filters.q);

    function applyFilters(nextStatus: TrackingStatus | null, nextQuery: string) {
        const params: Record<string, string> = {};
        if (nextStatus) params.status = nextStatus;
        if (nextQuery.trim()) params.q = nextQuery.trim();

        router.get('/', params, { preserveState: true, replace: true });
    }

    function handleSearch(event: FormEvent) {
        event.preventDefault();
        applyFilters(filters.status, query);
    }

    function handleStatusUpdate(entryId: number, status: TrackingStatus) {
        router.patch(`/library/${entryId}`, { tracking_status: status }, { preserveScroll: true });
    }

    const tabs: Array<{ value: TrackingStatus | null; label: string; count: number }> = [
        { value: null, label: 'Todos', count: counts.all },
        { value: 'reading', label: 'Lendo', count: counts.reading },
        { value: 'plan_to_read', label: 'Planejo ler', count: counts.planToRead },
        { value: 'completed', label: 'Concluído', count: counts.completed },
        { value: 'on_hold', label: 'Em pausa', count: counts.onHold },
        { value: 'dropped', label: 'Abandonado', count: counts.dropped },
    ];

    return (
        <AppLayout title="Biblioteca">
            <div className="flex flex-col gap-4">
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <div>
                        <h1 className="text-lg font-semibold text-white sm:text-xl">Minha biblioteca</h1>
                        <p className="text-xs text-zinc-400">
                            {counts.all} {counts.all === 1 ? 'obra salva' : 'obras salvas'}
                        </p>
                    </div>

                    <div className="flex w-full items-center gap-2 sm:w-auto">
                        <form onSubmit={handleSearch} className="flex flex-1 gap-1.5 sm:w-64">
                            <label htmlFor="library-filter" className="sr-only">
                                Filtrar biblioteca
                            </label>
                            <input
                                id="library-filter"
                                type="search"
                                value={query}
                                onChange={(event) => setQuery(event.target.value)}
                                enterKeyHint="search"
                                placeholder="Filtrar título ou fonte..."
                                className="w-full rounded-lg border border-zinc-800 bg-zinc-900 px-3 py-1.5 text-xs text-white placeholder:text-zinc-500 focus:border-indigo-400 focus:outline-none sm:text-sm"
                            />
                        </form>

                        <Link
                            href="/catalog"
                            className="shrink-0 rounded-lg bg-indigo-500 px-3 py-1.5 text-xs font-medium text-white transition hover:bg-indigo-400 sm:text-sm"
                        >
                            Explorar
                        </Link>
                    </div>
                </div>

                <div
                    role="tablist"
                    aria-label="Filtrar por estado de acompanhamento"
                    className="flex flex-wrap items-center gap-1.5"
                >
                    {tabs.map((tab) => {
                        const active = filters.status === tab.value;
                        return (
                            <button
                                key={tab.label}
                                type="button"
                                role="tab"
                                aria-selected={active}
                                onClick={() => applyFilters(tab.value, query)}
                                className={
                                    active
                                        ? 'inline-flex items-center gap-1.5 rounded-full bg-indigo-500/20 px-3 py-1 text-xs font-medium text-indigo-200 ring-1 ring-indigo-500/40'
                                        : 'inline-flex items-center gap-1.5 rounded-full bg-zinc-900 px-3 py-1 text-xs font-medium text-zinc-400 ring-1 ring-zinc-800 transition hover:text-zinc-200'
                                }
                            >
                                <span>{tab.label}</span>
                                <span className="text-[11px] opacity-75">{tab.count}</span>
                            </button>
                        );
                    })}
                </div>

                {items.length === 0 ? (
                    <StatePanel
                        title={counts.all === 0 ? 'Sua biblioteca está vazia' : 'Nenhuma obra corresponde aos filtros'}
                        description={
                            counts.all === 0
                                ? 'Pesquise mangás nas fontes configuradas do Suwayomi e adicione suas obras favoritas aqui.'
                                : 'Tente limpar a busca ou selecionar outro estado de acompanhamento.'
                        }
                        action={
                            counts.all === 0 ? (
                                <Link
                                    href="/catalog"
                                    className="rounded-lg bg-indigo-500 px-4 py-2 text-xs font-medium text-white transition hover:bg-indigo-400 sm:text-sm"
                                >
                                    Ir para o catálogo
                                </Link>
                            ) : (
                                <button
                                    type="button"
                                    onClick={() => {
                                        setQuery('');
                                        applyFilters(null, '');
                                    }}
                                    className="rounded-lg border border-zinc-700 bg-zinc-800 px-3.5 py-1.5 text-xs font-medium text-zinc-100 hover:bg-zinc-700"
                                >
                                    Limpar filtros
                                </button>
                            )
                        }
                    />
                ) : (
                    <MangaGrid>
                        {items.map((item, index) => {
                            const updatedLabel = formatDate(item.lastUpdatedAt ?? item.addedAt);
                            return (
                                <MangaCard
                                    key={item.entryId}
                                    href={item.remoteId ? `/mangas/${item.remoteId}` : null}
                                    title={item.title}
                                    coverUrl={item.coverUrl}
                                    sourceName={item.sourceName}
                                    priority={index < 2}
                                    topLeftBadge={<TrackingStatusBadge status={item.trackingStatus} />}
                                    subtitle={updatedLabel ? `Atualizado em ${updatedLabel}` : undefined}
                                    footer={
                                        <div className="flex flex-col gap-1.5">
                                            <div className="text-[11px]">
                                                {!item.trackingEnabled ? (
                                                    <span className="text-zinc-500">Acompanhamento pausado</span>
                                                ) : !item.trackingConfigured ? (
                                                    <span className="font-medium text-amber-400">
                                                        Configurar acompanhamento
                                                    </span>
                                                ) : item.pendingReleasesCount > 0 ? (
                                                    <span className="font-medium text-indigo-400">
                                                        {item.pendingReleasesCount} novo
                                                        {item.pendingReleasesCount === 1 ? '' : 's'} capítulo
                                                        {item.pendingReleasesCount === 1 ? '' : 's'}
                                                    </span>
                                                ) : (
                                                    <span className="text-zinc-400">Atualizado</span>
                                                )}
                                            </div>
                                            <div className="flex items-center justify-between gap-1.5">
                                                <label htmlFor={`status-${item.entryId}`} className="sr-only">
                                                    Estado de {item.title}
                                                </label>
                                                <select
                                                    id={`status-${item.entryId}`}
                                                    value={item.trackingStatus}
                                                    onChange={(event) =>
                                                        handleStatusUpdate(
                                                            item.entryId,
                                                            event.target.value as TrackingStatus,
                                                        )
                                                    }
                                                    className="w-full rounded border border-zinc-800 bg-zinc-950 px-1.5 py-1 text-[11px] text-zinc-200 focus:border-indigo-400 focus:outline-none"
                                                >
                                                    {TRACKING_STATUS_OPTIONS.map((option) => (
                                                        <option key={option.value} value={option.value}>
                                                            {option.label}
                                                        </option>
                                                    ))}
                                                </select>
                                            </div>
                                        </div>
                                    }
                                />
                            );
                        })}
                    </MangaGrid>
                )}
            </div>
        </AppLayout>
    );
}
