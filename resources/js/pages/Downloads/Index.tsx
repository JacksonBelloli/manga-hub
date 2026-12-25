import { Link, router } from '@inertiajs/react';
import { useEffect } from 'react';

import StatePanel from '../../components/StatePanel';
import AppLayout from '../../layouts/AppLayout';
import {
    DOWNLOAD_STATUS_LABELS,
    type DownloadCounts,
    type DownloadItem,
    type DownloadStatus,
    type StorageUsage,
} from '../../types/manga';

interface Props {
    downloads: DownloadItem[];
    counts: DownloadCounts;
    filters: {
        status: string | null;
    };
    storageUsage: StorageUsage;
}

const STATUS_BADGE_STYLES: Record<DownloadStatus, string> = {
    pending: 'border-zinc-700 bg-zinc-800 text-zinc-200',
    downloading: 'border-indigo-500/40 bg-indigo-500/20 text-indigo-200',
    completed: 'border-emerald-500/40 bg-emerald-500/15 text-emerald-300',
    failed: 'border-rose-500/40 bg-rose-500/15 text-rose-200',
    cancelled: 'border-amber-500/40 bg-amber-500/15 text-amber-200',
};

function formatBytes(bytes: number | null): string {
    if (bytes === null || bytes < 0) return '—';
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
    if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
    return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

function formatDate(iso: string | null): string | null {
    if (!iso) return null;
    const parsed = new Date(iso);
    if (Number.isNaN(parsed.getTime())) return null;

    return new Intl.DateTimeFormat('pt-BR', {
        day: '2-digit',
        month: 'short',
        year: 'numeric',
        hour: '2-digit',
        minute: '2-digit',
    }).format(parsed);
}

export default function DownloadsIndex({ downloads, counts, filters, storageUsage }: Props) {
    const activeTab = filters.status ?? 'all';

    useEffect(() => {
        if (counts.active === 0) return;

        const timer = window.setInterval(() => {
            router.reload({ only: ['downloads', 'counts', 'storageUsage'] });
        }, 4000);

        return () => window.clearInterval(timer);
    }, [counts.active]);

    function selectTab(next: string) {
        const params = next === 'all' ? {} : { status: next };
        router.get('/downloads', params, { preserveState: true, replace: true });
    }

    const storagePercent =
        storageUsage.maxBytes > 0
            ? Math.min(100, Math.round((storageUsage.usedBytes / storageUsage.maxBytes) * 100))
            : 0;

    const tabs = [
        { key: 'all', label: 'Todos', count: counts.all },
        { key: 'active', label: 'Em andamento', count: counts.active },
        { key: 'completed', label: 'Concluídos', count: counts.completed },
        { key: 'failed', label: 'Falhos', count: counts.failed },
        { key: 'cancelled', label: 'Cancelados', count: counts.cancelled },
    ];

    return (
        <AppLayout title="Downloads">
            <div className="flex flex-col gap-4">
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <div>
                        <h1 className="text-lg font-semibold text-white sm:text-xl">Downloads</h1>
                        <p className="text-xs text-zinc-400">
                            Armazenamento usado: {formatBytes(storageUsage.usedBytes)}
                            {storageUsage.maxBytes > 0
                                ? ` de ${formatBytes(storageUsage.maxBytes)} (${storagePercent}%)`
                                : ''}
                        </p>
                    </div>

                    <button
                        type="button"
                        onClick={() => router.reload({ only: ['downloads', 'counts', 'storageUsage'] })}
                        className="rounded-lg border border-zinc-800 bg-zinc-900 px-3 py-1.5 text-xs font-medium text-zinc-200 hover:border-zinc-700 hover:text-white"
                    >
                        Atualizar
                    </button>
                </div>

                {storageUsage.maxBytes > 0 && (
                    <div
                        aria-label="Uso de armazenamento"
                        className="h-1.5 w-full overflow-hidden rounded-full bg-zinc-900"
                    >
                        <div
                            className={`h-full transition-[width] ${
                                storagePercent >= 90 ? 'bg-rose-500' : 'bg-indigo-500'
                            }`}
                            style={{ width: `${storagePercent}%` }}
                        />
                    </div>
                )}

                <div
                    role="tablist"
                    aria-label="Filtrar downloads por status"
                    className="flex flex-wrap items-center gap-1.5"
                >
                    {tabs.map((tab) => {
                        const selected = activeTab === tab.key;
                        return (
                            <button
                                key={tab.key}
                                type="button"
                                role="tab"
                                aria-selected={selected}
                                onClick={() => selectTab(tab.key)}
                                className={
                                    selected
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

                {downloads.length === 0 ? (
                    <StatePanel
                        title={counts.all === 0 ? 'Nenhum download na fila ainda' : 'Nenhum download neste filtro'}
                        description={
                            counts.all === 0
                                ? 'Abra a página de detalhes de um mangá para baixar capítulos individuais ou em lote.'
                                : 'Selecione outra aba acima para ver os demais downloads.'
                        }
                        action={
                            counts.all === 0 ? (
                                <Link
                                    href="/catalog"
                                    className="rounded-lg bg-indigo-500 px-4 py-2 text-xs font-medium text-white hover:bg-indigo-400"
                                >
                                    Explorar catálogo
                                </Link>
                            ) : undefined
                        }
                    />
                ) : (
                    <ul className="divide-y divide-zinc-800/80 overflow-hidden rounded-xl border border-zinc-800 bg-zinc-900/60">
                        {downloads.map((item) => {
                            const progress =
                                item.totalPages > 0
                                    ? Math.min(100, Math.round((item.downloadedPages / item.totalPages) * 100))
                                    : item.status === 'completed'
                                      ? 100
                                      : 0;
                            const completedLabel = formatDate(item.completedAt);

                            return (
                                <li
                                    key={item.id}
                                    className="flex flex-col gap-3 p-3.5 sm:flex-row sm:items-center sm:justify-between"
                                >
                                    <div className="flex min-w-0 flex-1 items-start gap-3">
                                        {item.mangaCoverUrl && (
                                            <img
                                                src={item.mangaCoverUrl}
                                                alt=""
                                                loading="lazy"
                                                className="h-14 w-10 shrink-0 rounded border border-zinc-800 object-cover"
                                            />
                                        )}

                                        <div className="min-w-0 flex-1">
                                            <div className="flex flex-wrap items-center gap-2">
                                                <span
                                                    className={`inline-flex items-center rounded border px-1.5 py-0.5 text-[11px] font-medium ${STATUS_BADGE_STYLES[item.status]}`}
                                                >
                                                    {DOWNLOAD_STATUS_LABELS[item.status]}
                                                </span>
                                                <span className="text-xs text-zinc-500">{item.sourceName}</span>
                                            </div>

                                            <p className="mt-1 truncate text-sm font-medium text-white">
                                                {item.mangaRemoteId && item.chapterRemoteId ? (
                                                    <Link
                                                        href={`/mangas/${item.mangaRemoteId}/chapters/${item.chapterRemoteId}`}
                                                        className="hover:text-indigo-300"
                                                    >
                                                        {item.chapterName}
                                                    </Link>
                                                ) : (
                                                    item.chapterName
                                                )}
                                            </p>

                                            <p className="truncate text-xs text-zinc-400">
                                                {item.mangaRemoteId ? (
                                                    <Link
                                                        href={`/mangas/${item.mangaRemoteId}`}
                                                        className="hover:text-zinc-200"
                                                    >
                                                        {item.mangaTitle}
                                                    </Link>
                                                ) : (
                                                    item.mangaTitle
                                                )}
                                            </p>

                                            <div className="mt-2 flex flex-wrap items-center gap-x-3 gap-y-1 text-[11px] text-zinc-400">
                                                <span>
                                                    {item.totalPages > 0
                                                        ? `${item.downloadedPages} / ${item.totalPages} páginas (${progress}%)`
                                                        : 'Aguardando páginas'}
                                                </span>
                                                {item.fileSizeBytes !== null && (
                                                    <span>· {formatBytes(item.fileSizeBytes)}</span>
                                                )}
                                                {completedLabel && <span>· Concluído em {completedLabel}</span>}
                                            </div>

                                            {(item.status === 'downloading' || item.status === 'pending') && (
                                                <div className="mt-1.5 h-1.5 w-full max-w-xs overflow-hidden rounded-full bg-zinc-800">
                                                    <div
                                                        className="h-full bg-indigo-500 transition-[width]"
                                                        style={{ width: `${progress}%` }}
                                                    />
                                                </div>
                                            )}

                                            {item.errorMessage && (
                                                <p role="alert" className="mt-1.5 text-xs text-rose-300">
                                                    {item.errorMessage}
                                                </p>
                                            )}
                                        </div>
                                    </div>

                                    <div className="flex shrink-0 flex-wrap items-center gap-1.5">
                                        {item.status === 'completed' && (
                                            <a
                                                href={`/downloads/${item.id}/file`}
                                                className="rounded-lg bg-emerald-600 px-2.5 py-1 text-xs font-medium text-white transition hover:bg-emerald-500"
                                            >
                                                Baixar CBZ
                                            </a>
                                        )}
                                        {(item.status === 'pending' || item.status === 'downloading') && (
                                            <button
                                                type="button"
                                                onClick={() =>
                                                    router.post(
                                                        `/downloads/${item.id}/cancel`,
                                                        {},
                                                        { preserveScroll: true },
                                                    )
                                                }
                                                className="rounded-md border border-amber-500/40 bg-amber-500/15 px-2.5 py-1 text-xs font-medium text-amber-200 hover:bg-amber-500/25"
                                            >
                                                Cancelar
                                            </button>
                                        )}

                                        {(item.status === 'failed' || item.status === 'cancelled') && (
                                            <button
                                                type="button"
                                                onClick={() =>
                                                    router.post(
                                                        `/downloads/${item.id}/retry`,
                                                        {},
                                                        { preserveScroll: true },
                                                    )
                                                }
                                                className="rounded-md border border-indigo-500/40 bg-indigo-500/20 px-2.5 py-1 text-xs font-medium text-indigo-200 hover:bg-indigo-500/30"
                                            >
                                                Tentar novamente
                                            </button>
                                        )}

                                        <button
                                            type="button"
                                            onClick={() =>
                                                router.delete(`/downloads/${item.id}`, {
                                                    preserveScroll: true,
                                                })
                                            }
                                            className="rounded-md border border-zinc-700 bg-zinc-800 px-2.5 py-1 text-xs font-medium text-zinc-300 hover:border-rose-500/40 hover:text-rose-200"
                                        >
                                            Excluir
                                        </button>
                                    </div>
                                </li>
                            );
                        })}
                    </ul>
                )}
            </div>
        </AppLayout>
    );
}
