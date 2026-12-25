import { Link, router } from '@inertiajs/react';
import { useState } from 'react';

import StatePanel from '../../components/StatePanel';
import { TrackingStatusBadge } from '../../components/StatusBadge';
import AppLayout from '../../layouts/AppLayout';
import type { ReleaseMangaGroup, ReleasesSummary } from '../../types/manga';

interface Props {
    summary: ReleasesSummary;
    items: ReleaseMangaGroup[];
    filters: {
        filter?: string | null;
    };
}

type FilterKey = 'all' | 'updated' | 'unconfigured' | 'failed' | 'disabled';

const FILTER_TABS: Array<{ key: FilterKey; label: string }> = [
    { key: 'all', label: 'Todos os releases' },
    { key: 'updated', label: 'Com novidades' },
    { key: 'unconfigured', label: 'Sem marco inicial' },
    { key: 'failed', label: 'Com falha' },
    { key: 'disabled', label: 'Desativados' },
];

function formatDateTime(value: string | null): string | null {
    if (!value) return null;
    const parsed = new Date(value);
    if (Number.isNaN(parsed.getTime())) return null;
    return parsed.toLocaleString('pt-BR', {
        day: '2-digit',
        month: '2-digit',
        year: 'numeric',
        hour: '2-digit',
        minute: '2-digit',
    });
}

function formatBytes(bytes: number | null): string | null {
    if (bytes === null || bytes <= 0) return null;
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export default function ReleasesIndex({ summary, items, filters }: Props) {
    const activeFilter: FilterKey =
        filters.filter && FILTER_TABS.some((tab) => tab.key === filters.filter) ? (filters.filter as FilterKey) : 'all';

    const [selectedBaselines, setSelectedBaselines] = useState<Record<number, string>>({});
    const [busyKey, setBusyKey] = useState<string | null>(null);

    function handleFilterChange(next: FilterKey) {
        router.get('/releases', next === 'all' ? {} : { filter: next }, { preserveState: true, preserveScroll: true });
    }

    function handleRefreshAll() {
        router.post(
            '/releases/refresh',
            {},
            {
                preserveScroll: true,
                onStart: () => setBusyKey('refresh-all'),
                onFinish: () => setBusyKey(null),
            },
        );
    }

    function handleRefreshManga(mangaId: number) {
        router.post(
            `/releases/mangas/${mangaId}/refresh`,
            {},
            {
                preserveScroll: true,
                onStart: () => setBusyKey(`refresh-${mangaId}`),
                onFinish: () => setBusyKey(null),
            },
        );
    }

    function handleToggleTracking(group: ReleaseMangaGroup) {
        router.patch(
            `/library/${group.entryId}/tracking`,
            { tracking_enabled: !group.trackingEnabled },
            {
                preserveScroll: true,
                onStart: () => setBusyKey(`toggle-${group.entryId}`),
                onFinish: () => setBusyKey(null),
            },
        );
    }

    function handleBaselineAction(
        group: ReleaseMangaGroup,
        mode: 'all_current' | 'from_beginning' | 'chapter' | 'last_acquired',
    ) {
        const selected =
            selectedBaselines[group.entryId] ?? (group.baselineChapterId ? String(group.baselineChapterId) : '');

        if (mode === 'chapter' && !selected) {
            return;
        }

        const payload: { baseline_mode: string; baseline_chapter_id?: number } = {
            baseline_mode: mode,
        };
        if (mode === 'chapter') {
            payload.baseline_chapter_id = Number(selected);
        }

        router.patch(`/library/${group.entryId}/tracking`, payload, {
            preserveScroll: true,
            onStart: () => setBusyKey(`baseline-${group.entryId}`),
            onFinish: () => setBusyKey(null),
        });
    }

    function handleEnqueueChapter(mangaRemoteId: string | null, chapterRemoteId: string | null) {
        if (!mangaRemoteId || !chapterRemoteId) return;

        router.post(
            '/downloads',
            {
                manga_remote_id: mangaRemoteId,
                chapter_remote_ids: [chapterRemoteId],
            },
            {
                preserveScroll: true,
                onStart: () => setBusyKey(`dl-${chapterRemoteId}`),
                onFinish: () => setBusyKey(null),
            },
        );
    }

    const lastCheckedLabel = formatDateTime(summary.lastCheckedAt);

    return (
        <AppLayout title="Releases">
            <div className="space-y-6">
                <section className="flex flex-col gap-4 border-b border-zinc-800 pb-5 sm:flex-row sm:items-end sm:justify-between">
                    <div>
                        <h1 className="text-2xl font-semibold tracking-tight text-white">Releases</h1>
                        <p className="mt-1 text-sm text-zinc-400">
                            Novos capítulos dos mangás acompanhados na sua biblioteca.
                            {lastCheckedLabel
                                ? ` Última verificação: ${lastCheckedLabel}.`
                                : ` Intervalo configurado: ${summary.checkIntervalMinutes} min.`}
                        </p>
                    </div>

                    <div className="flex flex-wrap items-center gap-2">
                        <button
                            type="button"
                            disabled={busyKey === 'refresh-all' || summary.trackedCount === 0}
                            onClick={handleRefreshAll}
                            className="inline-flex cursor-pointer items-center justify-center rounded-lg bg-indigo-600 px-3.5 py-2 text-xs font-medium text-white transition hover:bg-indigo-500 disabled:cursor-not-allowed disabled:opacity-50"
                        >
                            {busyKey === 'refresh-all' ? 'Enfileirando...' : 'Atualizar todos'}
                        </button>
                        <Link
                            href="/downloads"
                            className="inline-flex items-center justify-center rounded-lg border border-zinc-700 bg-zinc-900 px-3 py-2 text-xs font-medium text-zinc-200 transition hover:border-zinc-600 hover:bg-zinc-800"
                        >
                            Ver downloads
                        </Link>
                    </div>
                </section>

                <section
                    aria-label="Resumo de acompanhamento"
                    className="grid grid-cols-2 gap-3 sm:grid-cols-3 lg:grid-cols-5"
                >
                    <div className="rounded-xl border border-zinc-800 bg-zinc-900/60 p-3.5">
                        <p className="text-xs text-zinc-400">Acompanhados</p>
                        <p className="mt-1 text-xl font-semibold text-white">{summary.trackedCount}</p>
                    </div>
                    <div className="rounded-xl border border-zinc-800 bg-zinc-900/60 p-3.5">
                        <p className="text-xs text-zinc-400">Mangás com novidades</p>
                        <p className="mt-1 text-xl font-semibold text-indigo-400">{summary.updatedMangaCount}</p>
                    </div>
                    <div className="rounded-xl border border-zinc-800 bg-zinc-900/60 p-3.5">
                        <p className="text-xs text-zinc-400">Capítulos pendentes</p>
                        <p className="mt-1 text-xl font-semibold text-white">{summary.pendingChaptersCount}</p>
                    </div>
                    <div className="rounded-xl border border-zinc-800 bg-zinc-900/60 p-3.5">
                        <p className="text-xs text-zinc-400">Sem marco inicial</p>
                        <p className="mt-1 text-xl font-semibold text-amber-400">{summary.unconfiguredCount}</p>
                    </div>
                    <div className="rounded-xl border border-zinc-800 bg-zinc-900/60 p-3.5">
                        <p className="text-xs text-zinc-400">Com falha</p>
                        <p className="mt-1 text-xl font-semibold text-rose-400">{summary.failedCount}</p>
                    </div>
                </section>

                <nav aria-label="Filtros de releases" className="flex flex-wrap gap-2">
                    {FILTER_TABS.map((tab) => {
                        const active = tab.key === activeFilter;
                        return (
                            <button
                                key={tab.key}
                                type="button"
                                onClick={() => handleFilterChange(tab.key)}
                                className={`cursor-pointer rounded-lg px-3 py-1.5 text-xs font-medium transition ${
                                    active
                                        ? 'bg-zinc-100 text-zinc-950'
                                        : 'border border-zinc-800 bg-zinc-900/70 text-zinc-300 hover:border-zinc-700 hover:bg-zinc-800'
                                }`}
                            >
                                {tab.label}
                            </button>
                        );
                    })}
                </nav>

                {summary.totalLibraryCount === 0 ? (
                    <StatePanel
                        title="Sua biblioteca está vazia"
                        description="Adicione mangás pelo catálogo para acompanhar novos capítulos automaticamente."
                        action={
                            <Link
                                href="/catalog"
                                className="rounded-lg bg-indigo-600 px-3.5 py-2 text-xs font-medium text-white hover:bg-indigo-500"
                            >
                                Explorar catálogo
                            </Link>
                        }
                    />
                ) : items.length === 0 ? (
                    <StatePanel
                        title={
                            activeFilter === 'failed'
                                ? 'Nenhum mangá com falha de atualização'
                                : activeFilter === 'unconfigured'
                                  ? 'Todos os mangás acompanhados já têm marco inicial'
                                  : activeFilter === 'disabled'
                                    ? 'Nenhum mangá com acompanhamento desativado'
                                    : 'Nenhum lançamento pendente no momento'
                        }
                        description={
                            activeFilter === 'all' || activeFilter === 'updated'
                                ? 'Quando novos capítulos forem publicados após o marco inicial configurado, eles aparecerão aqui.'
                                : 'Altere o filtro acima para visualizar outros mangás da sua biblioteca.'
                        }
                    />
                ) : (
                    <div className="space-y-4">
                        {items.map((group) => {
                            const selectedValue =
                                selectedBaselines[group.entryId] ??
                                (group.baselineChapterId ? String(group.baselineChapterId) : '');
                            const groupLastChecked = formatDateTime(group.lastCheckedAt);

                            return (
                                <article
                                    key={group.entryId}
                                    className="rounded-xl border border-zinc-800 bg-zinc-900/50 p-4 sm:p-5"
                                >
                                    <div className="flex flex-col gap-4 sm:flex-row sm:items-start">
                                        <Link
                                            href={group.mangaRemoteId ? `/mangas/${group.mangaRemoteId}` : '#'}
                                            className="h-28 w-20 shrink-0 overflow-hidden rounded-lg border border-zinc-800 bg-zinc-950"
                                        >
                                            {group.coverUrl ? (
                                                <img
                                                    src={group.coverUrl}
                                                    alt={group.title}
                                                    loading="lazy"
                                                    className="size-full object-cover"
                                                />
                                            ) : (
                                                <div className="flex size-full items-center justify-center px-2 text-center text-[11px] text-zinc-500">
                                                    {group.title}
                                                </div>
                                            )}
                                        </Link>

                                        <div className="min-w-0 flex-1 space-y-3">
                                            <div className="flex flex-col gap-2 sm:flex-row sm:items-start sm:justify-between">
                                                <div className="min-w-0">
                                                    <div className="flex flex-wrap items-center gap-2">
                                                        <TrackingStatusBadge status={group.trackingStatus} />
                                                        <span className="rounded border border-zinc-800 bg-zinc-950/70 px-2 py-0.5 text-[11px] text-zinc-400">
                                                            {group.sourceName}
                                                        </span>
                                                        {group.pendingCount > 0 && (
                                                            <span className="rounded-full bg-indigo-500/15 px-2.5 py-0.5 text-[11px] font-medium text-indigo-300">
                                                                {group.pendingCount} novo
                                                                {group.pendingCount === 1 ? '' : 's'} capítulo
                                                                {group.pendingCount === 1 ? '' : 's'}
                                                            </span>
                                                        )}
                                                        {!group.trackingEnabled && (
                                                            <span className="rounded-full bg-zinc-800 px-2.5 py-0.5 text-[11px] text-zinc-400">
                                                                Acompanhamento desativado
                                                            </span>
                                                        )}
                                                        {group.trackingEnabled && !group.trackingInitialized && (
                                                            <span className="rounded-full bg-amber-500/15 px-2.5 py-0.5 text-[11px] font-medium text-amber-300">
                                                                Configurar marco inicial
                                                            </span>
                                                        )}
                                                    </div>

                                                    <h2 className="mt-1.5 text-lg font-semibold text-white">
                                                        {group.mangaRemoteId ? (
                                                            <Link
                                                                href={`/mangas/${group.mangaRemoteId}`}
                                                                className="hover:text-indigo-300"
                                                            >
                                                                {group.title}
                                                            </Link>
                                                        ) : (
                                                            group.title
                                                        )}
                                                    </h2>

                                                    <div className="mt-1 flex flex-wrap gap-x-4 gap-y-1 text-xs text-zinc-400">
                                                        <span>
                                                            Marco inicial:{' '}
                                                            <strong className="font-medium text-zinc-200">
                                                                {group.trackingInitialized
                                                                    ? (group.baselineChapterName ?? 'Desde o início')
                                                                    : 'Não configurado'}
                                                            </strong>
                                                        </span>
                                                        {group.lastAcquiredChapterName && (
                                                            <span>
                                                                Último adquirido:{' '}
                                                                <strong className="font-medium text-zinc-200">
                                                                    {group.lastAcquiredChapterName}
                                                                </strong>
                                                            </span>
                                                        )}
                                                        {group.latestAvailableChapterName && (
                                                            <span>
                                                                Último disponível:{' '}
                                                                <strong className="font-medium text-zinc-200">
                                                                    {group.latestAvailableChapterName}
                                                                </strong>
                                                            </span>
                                                        )}
                                                        <span>Verificado: {groupLastChecked ?? 'Ainda não'}</span>
                                                    </div>
                                                </div>

                                                <div className="flex shrink-0 flex-wrap items-center gap-2">
                                                    <button
                                                        type="button"
                                                        disabled={busyKey === `refresh-${group.mangaId}`}
                                                        onClick={() => handleRefreshManga(group.mangaId)}
                                                        className="cursor-pointer rounded-lg border border-zinc-700 bg-zinc-800 px-2.5 py-1.5 text-xs font-medium text-zinc-200 transition hover:bg-zinc-700 disabled:opacity-50"
                                                    >
                                                        {busyKey === `refresh-${group.mangaId}`
                                                            ? 'Verificando...'
                                                            : 'Atualizar mangá'}
                                                    </button>
                                                    <button
                                                        type="button"
                                                        disabled={busyKey === `toggle-${group.entryId}`}
                                                        onClick={() => handleToggleTracking(group)}
                                                        className="cursor-pointer rounded-lg border border-zinc-700 bg-zinc-900 px-2.5 py-1.5 text-xs font-medium text-zinc-300 transition hover:bg-zinc-800 disabled:opacity-50"
                                                    >
                                                        {group.trackingEnabled ? 'Desativar' : 'Ativar'}
                                                    </button>
                                                </div>
                                            </div>

                                            {group.consecutiveFailures > 0 && group.lastError && (
                                                <div className="rounded-lg border border-rose-500/30 bg-rose-500/10 px-3 py-2 text-xs text-rose-200">
                                                    Falha na última verificação ({group.consecutiveFailures}
                                                    x): {group.lastError}
                                                </div>
                                            )}

                                            <div className="flex flex-wrap items-center gap-2 rounded-lg border border-zinc-800/80 bg-zinc-950/60 p-2.5">
                                                <select
                                                    aria-label={`Marco inicial de ${group.title}`}
                                                    value={selectedValue}
                                                    onChange={(e) =>
                                                        setSelectedBaselines((prev) => ({
                                                            ...prev,
                                                            [group.entryId]: e.target.value,
                                                        }))
                                                    }
                                                    className="min-w-48 flex-1 rounded-md border border-zinc-700 bg-zinc-900 px-2.5 py-1.5 text-xs text-zinc-100 focus:border-indigo-500 focus:outline-none sm:max-w-xs"
                                                >
                                                    <option value="">Selecione um capítulo como marco...</option>
                                                    {group.availableChapters.map((ch) => (
                                                        <option key={ch.id} value={String(ch.id)}>
                                                            {ch.name}
                                                        </option>
                                                    ))}
                                                </select>
                                                <button
                                                    type="button"
                                                    disabled={!selectedValue || busyKey === `baseline-${group.entryId}`}
                                                    onClick={() => handleBaselineAction(group, 'chapter')}
                                                    className="cursor-pointer rounded-md bg-zinc-100 px-2.5 py-1.5 text-xs font-medium text-zinc-950 transition hover:bg-white disabled:cursor-not-allowed disabled:opacity-40"
                                                >
                                                    Aplicar capítulo
                                                </button>
                                                <button
                                                    type="button"
                                                    disabled={busyKey === `baseline-${group.entryId}`}
                                                    onClick={() => handleBaselineAction(group, 'all_current')}
                                                    className="cursor-pointer rounded-md border border-zinc-700 bg-zinc-900 px-2.5 py-1.5 text-xs text-zinc-200 transition hover:bg-zinc-800"
                                                >
                                                    Considerar todos atuais
                                                </button>
                                                <button
                                                    type="button"
                                                    disabled={busyKey === `baseline-${group.entryId}`}
                                                    onClick={() => handleBaselineAction(group, 'from_beginning')}
                                                    className="cursor-pointer rounded-md border border-zinc-700 bg-zinc-900 px-2.5 py-1.5 text-xs text-zinc-200 transition hover:bg-zinc-800"
                                                >
                                                    Desde o início
                                                </button>
                                                {group.suggestedBaselineChapterId && (
                                                    <button
                                                        type="button"
                                                        disabled={busyKey === `baseline-${group.entryId}`}
                                                        onClick={() => handleBaselineAction(group, 'last_acquired')}
                                                        className="cursor-pointer rounded-md border border-indigo-500/40 bg-indigo-500/10 px-2.5 py-1.5 text-xs text-indigo-200 transition hover:bg-indigo-500/20"
                                                    >
                                                        Usar último adquirido ({group.suggestedBaselineChapterName})
                                                    </button>
                                                )}
                                            </div>
                                        </div>
                                    </div>

                                    {group.pendingChapters.length > 0 && (
                                        <div className="mt-4 divide-y divide-zinc-800/80 rounded-lg border border-zinc-800 bg-zinc-950/50">
                                            {group.pendingChapters.map((chapter) => {
                                                const sizeLabel = formatBytes(chapter.fileSizeBytes);
                                                const isQueued =
                                                    chapter.downloadStatus === 'pending' ||
                                                    chapter.downloadStatus === 'downloading';

                                                return (
                                                    <div
                                                        key={chapter.chapterId}
                                                        className="flex flex-col gap-2 px-3.5 py-2.5 sm:flex-row sm:items-center sm:justify-between"
                                                    >
                                                        <div className="min-w-0">
                                                            <p className="truncate text-sm font-medium text-zinc-100">
                                                                {chapter.name}
                                                            </p>
                                                            <p className="text-xs text-zinc-400">
                                                                {chapter.scanlator ? `${chapter.scanlator} · ` : ''}
                                                                {formatDateTime(chapter.releaseAt) ?? chapter.releaseAt}
                                                                {sizeLabel ? ` · ${sizeLabel}` : ''}
                                                            </p>
                                                        </div>

                                                        <div className="flex shrink-0 flex-wrap items-center gap-2">
                                                            {group.mangaRemoteId && chapter.remoteId && (
                                                                <Link
                                                                    href={`/mangas/${group.mangaRemoteId}/chapters/${chapter.remoteId}`}
                                                                    className="rounded-md border border-zinc-700 bg-zinc-900 px-2.5 py-1 text-xs font-medium text-zinc-200 transition hover:bg-zinc-800"
                                                                >
                                                                    Ler
                                                                </Link>
                                                            )}

                                                            {chapter.cbzReady && chapter.downloadId ? (
                                                                <a
                                                                    href={`/downloads/${chapter.downloadId}/file`}
                                                                    className="rounded-md bg-emerald-600 px-2.5 py-1 text-xs font-medium text-white transition hover:bg-emerald-500"
                                                                >
                                                                    Baixar CBZ
                                                                </a>
                                                            ) : isQueued ? (
                                                                <span className="rounded-md border border-indigo-500/30 bg-indigo-500/10 px-2.5 py-1 text-xs font-medium text-indigo-300">
                                                                    {chapter.downloadStatus === 'downloading'
                                                                        ? 'Gerando CBZ...'
                                                                        : 'Na fila'}
                                                                </span>
                                                            ) : (
                                                                <button
                                                                    type="button"
                                                                    disabled={
                                                                        !group.mangaRemoteId ||
                                                                        !chapter.remoteId ||
                                                                        busyKey === `dl-${chapter.remoteId}`
                                                                    }
                                                                    onClick={() =>
                                                                        handleEnqueueChapter(
                                                                            group.mangaRemoteId,
                                                                            chapter.remoteId,
                                                                        )
                                                                    }
                                                                    className="cursor-pointer rounded-md bg-indigo-600 px-2.5 py-1 text-xs font-medium text-white transition hover:bg-indigo-500 disabled:opacity-50"
                                                                >
                                                                    Baixar
                                                                </button>
                                                            )}
                                                        </div>
                                                    </div>
                                                );
                                            })}
                                        </div>
                                    )}
                                </article>
                            );
                        })}
                    </div>
                )}
            </div>
        </AppLayout>
    );
}
