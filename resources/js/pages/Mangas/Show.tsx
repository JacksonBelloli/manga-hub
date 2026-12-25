import { Deferred, Form, Link, router } from '@inertiajs/react';
import { useState } from 'react';

import StatePanel from '../../components/StatePanel';
import { PublicationStatusBadge, TrackingStatusBadge } from '../../components/StatusBadge';
import AppLayout from '../../layouts/AppLayout';
import {
    DOWNLOAD_STATUS_LABELS,
    TRACKING_STATUS_OPTIONS,
    type ChapterDownloadState,
    type ChaptersPayload,
    type LibraryState,
    type MangaDetail,
    type MangaTrackingInfo,
    type TrackingStatus,
} from '../../types/manga';

interface Props {
    manga: MangaDetail | null;
    libraryEntry: LibraryState | null;
    tracking: MangaTrackingInfo | null;
    chapterDownloads: Record<string, ChapterDownloadState>;
    providerError: string | null;
    chapters?: ChaptersPayload;
}

function formatUploadDate(ms: number | null): string | null {
    if (!ms) return null;
    const date = new Date(ms);
    if (Number.isNaN(date.getTime())) return null;

    return new Intl.DateTimeFormat('pt-BR', {
        day: '2-digit',
        month: 'short',
        year: 'numeric',
    }).format(date);
}

function ChaptersSkeleton() {
    return (
        <div className="divide-y divide-zinc-800/80 rounded-xl border border-zinc-800 bg-zinc-900/60">
            {Array.from({ length: 6 }).map((_, index) => (
                <div key={index} className="flex items-center justify-between gap-4 px-4 py-3">
                    <div className="space-y-1.5">
                        <div className="h-3.5 w-48 animate-pulse rounded bg-zinc-800" />
                        <div className="h-3 w-28 animate-pulse rounded bg-zinc-800/80" />
                    </div>
                    <div className="h-3 w-20 animate-pulse rounded bg-zinc-800/80" />
                </div>
            ))}
        </div>
    );
}

export default function MangaShow({ manga, libraryEntry, tracking, chapterDownloads, providerError, chapters }: Props) {
    const [initialStatus, setInitialStatus] = useState<TrackingStatus>('plan_to_read');
    const [selectedChapters, setSelectedChapters] = useState<string[]>([]);
    const [submittingDownload, setSubmittingDownload] = useState(false);
    const [selectedBaselineId, setSelectedBaselineId] = useState<string>(
        tracking?.baselineChapterId ? String(tracking.baselineChapterId) : '',
    );
    const [trackingBusy, setTrackingBusy] = useState(false);

    function handleToggleTracking() {
        if (!tracking) return;
        router.patch(
            `/library/${tracking.entryId}/tracking`,
            { tracking_enabled: !tracking.trackingEnabled },
            {
                preserveScroll: true,
                onStart: () => setTrackingBusy(true),
                onFinish: () => setTrackingBusy(false),
            },
        );
    }

    function handleBaselineChange(mode: 'all_current' | 'from_beginning' | 'chapter' | 'last_acquired') {
        if (!tracking) return;
        const effectiveId =
            selectedBaselineId || (tracking.baselineChapterId ? String(tracking.baselineChapterId) : '');
        if (mode === 'chapter' && !effectiveId) return;

        const payload: { baseline_mode: string; baseline_chapter_id?: number } = {
            baseline_mode: mode,
        };
        if (mode === 'chapter') {
            payload.baseline_chapter_id = Number(effectiveId);
        }

        router.patch(`/library/${tracking.entryId}/tracking`, payload, {
            preserveScroll: true,
            onStart: () => setTrackingBusy(true),
            onFinish: () => setTrackingBusy(false),
        });
    }

    function handleRefreshMangaChapters() {
        if (!tracking) return;
        router.post(
            `/releases/mangas/${tracking.mangaId}/refresh`,
            {},
            {
                preserveScroll: true,
                onStart: () => setTrackingBusy(true),
                onFinish: () => setTrackingBusy(false),
            },
        );
    }

    function handleStatusChange(nextStatus: TrackingStatus) {
        if (!libraryEntry) return;
        router.patch(`/library/${libraryEntry.entryId}`, { tracking_status: nextStatus }, { preserveScroll: true });
    }

    function toggleChapterSelection(chapterRemoteId: string) {
        setSelectedChapters((prev) =>
            prev.includes(chapterRemoteId) ? prev.filter((id) => id !== chapterRemoteId) : [...prev, chapterRemoteId],
        );
    }

    function enqueueChapters(chapterRemoteIds: string[]) {
        if (!manga || chapterRemoteIds.length === 0) return;

        router.post(
            '/downloads',
            {
                manga_remote_id: manga.remoteId,
                chapter_remote_ids: chapterRemoteIds,
            },
            {
                preserveScroll: true,
                onStart: () => setSubmittingDownload(true),
                onFinish: () => {
                    setSubmittingDownload(false);
                    setSelectedChapters([]);
                },
            },
        );
    }

    if (providerError || !manga) {
        return (
            <AppLayout title="Detalhes do mangá">
                <StatePanel
                    tone="error"
                    title="Não foi possível carregar os detalhes da obra"
                    description={providerError ?? 'Obra indisponível no momento.'}
                    action={
                        <Link
                            href="/catalog"
                            className="rounded-lg border border-zinc-700 bg-zinc-800 px-3.5 py-1.5 text-xs font-medium text-zinc-100 hover:bg-zinc-700"
                        >
                            Voltar ao catálogo
                        </Link>
                    }
                />
            </AppLayout>
        );
    }

    const downloadableChapters =
        chapters?.items.filter((chapter) => {
            const state = chapterDownloads[chapter.external_id];
            return (
                !state || (state.status !== 'completed' && state.status !== 'pending' && state.status !== 'downloading')
            );
        }) ?? [];

    return (
        <AppLayout title={manga.title}>
            <div className="flex flex-col gap-6">
                <nav aria-label="Navegação estrutural" className="text-xs text-zinc-400">
                    <Link href="/catalog" className="hover:text-zinc-200">
                        Explorar
                    </Link>
                    <span className="mx-1.5">/</span>
                    <span className="text-zinc-200">{manga.sourceName}</span>
                </nav>

                <section className="flex flex-col gap-5 rounded-xl border border-zinc-800/90 bg-zinc-900/70 p-4 sm:flex-row sm:p-5">
                    <div className="mx-auto w-40 shrink-0 sm:mx-0 sm:w-48">
                        <div className="aspect-[2/3] overflow-hidden rounded-lg border border-zinc-800 bg-zinc-800 shadow-md">
                            {manga.coverUrl ? (
                                <img
                                    src={manga.coverUrl}
                                    alt={`Capa de ${manga.title}`}
                                    fetchPriority="high"
                                    className="size-full object-cover"
                                />
                            ) : (
                                <div className="flex size-full items-center justify-center px-3 text-center text-xs text-zinc-400">
                                    {manga.title}
                                </div>
                            )}
                        </div>
                    </div>

                    <div className="flex min-w-0 flex-1 flex-col gap-3">
                        <div>
                            <div className="flex flex-wrap items-center gap-2">
                                <PublicationStatusBadge status={manga.status} />
                                <span className="rounded border border-zinc-700 bg-zinc-800/80 px-2 py-0.5 text-[11px] font-medium text-zinc-300">
                                    {manga.sourceName}
                                </span>
                                {libraryEntry && <TrackingStatusBadge status={libraryEntry.trackingStatus} />}
                            </div>

                            <h1 className="mt-2 text-xl leading-tight font-semibold text-white sm:text-2xl">
                                {manga.title}
                            </h1>

                            <div className="mt-1.5 flex flex-wrap gap-x-4 gap-y-1 text-xs text-zinc-400">
                                {manga.author && (
                                    <span>
                                        <strong className="font-medium text-zinc-300">Autor:</strong> {manga.author}
                                    </span>
                                )}
                                {manga.artist && manga.artist !== manga.author && (
                                    <span>
                                        <strong className="font-medium text-zinc-300">Artista:</strong> {manga.artist}
                                    </span>
                                )}
                            </div>
                        </div>

                        {manga.genres.length > 0 && (
                            <ul aria-label="Gêneros" className="flex flex-wrap gap-1.5">
                                {manga.genres.map((genre) => (
                                    <li
                                        key={genre}
                                        className="rounded-md bg-zinc-800/90 px-2 py-0.5 text-[11px] text-zinc-300"
                                    >
                                        {genre}
                                    </li>
                                ))}
                            </ul>
                        )}

                        {manga.description && (
                            <p className="max-w-3xl text-sm leading-relaxed whitespace-pre-line text-zinc-300">
                                {manga.description}
                            </p>
                        )}

                        <div className="mt-auto flex flex-wrap items-center gap-2.5 pt-2">
                            {libraryEntry ? (
                                <>
                                    <label htmlFor="detail-tracking-status" className="sr-only">
                                        Estado de acompanhamento
                                    </label>
                                    <select
                                        id="detail-tracking-status"
                                        value={libraryEntry.trackingStatus}
                                        onChange={(event) => handleStatusChange(event.target.value as TrackingStatus)}
                                        className="rounded-lg border border-zinc-700 bg-zinc-950 px-3 py-2 text-xs font-medium text-zinc-100 focus:border-indigo-400 focus:outline-none sm:text-sm"
                                    >
                                        {TRACKING_STATUS_OPTIONS.map((option) => (
                                            <option key={option.value} value={option.value}>
                                                {option.label}
                                            </option>
                                        ))}
                                    </select>

                                    <Form action={`/library/${libraryEntry.entryId}`} method="delete">
                                        {({ processing }) => (
                                            <button
                                                type="submit"
                                                disabled={processing}
                                                className="rounded-lg border border-rose-500/40 bg-rose-500/15 px-3.5 py-2 text-xs font-medium text-rose-200 transition hover:bg-rose-500/25 disabled:opacity-60 sm:text-sm"
                                            >
                                                {processing ? 'Removendo...' : 'Remover da biblioteca'}
                                            </button>
                                        )}
                                    </Form>
                                </>
                            ) : (
                                <Form action="/library" method="post" className="flex flex-wrap items-center gap-2">
                                    {({ processing }) => (
                                        <>
                                            <input type="hidden" name="remote_id" value={manga.remoteId} />
                                            <label htmlFor="add-tracking-status" className="sr-only">
                                                Estado inicial
                                            </label>
                                            <select
                                                id="add-tracking-status"
                                                name="tracking_status"
                                                value={initialStatus}
                                                onChange={(event) =>
                                                    setInitialStatus(event.target.value as TrackingStatus)
                                                }
                                                className="rounded-lg border border-zinc-700 bg-zinc-950 px-3 py-2 text-xs font-medium text-zinc-100 focus:border-indigo-400 focus:outline-none sm:text-sm"
                                            >
                                                {TRACKING_STATUS_OPTIONS.map((option) => (
                                                    <option key={option.value} value={option.value}>
                                                        {option.label}
                                                    </option>
                                                ))}
                                            </select>

                                            <button
                                                type="submit"
                                                disabled={processing}
                                                className="rounded-lg bg-indigo-500 px-4 py-2 text-xs font-medium text-white transition hover:bg-indigo-400 disabled:opacity-60 sm:text-sm"
                                            >
                                                {processing ? 'Adicionando...' : 'Adicionar à biblioteca'}
                                            </button>
                                        </>
                                    )}
                                </Form>
                            )}

                            {manga.sourceUrl && (
                                <a
                                    href={manga.sourceUrl}
                                    target="_blank"
                                    rel="noopener noreferrer"
                                    className="rounded-lg border border-zinc-700 bg-zinc-900 px-3 py-2 text-xs font-medium text-zinc-300 transition hover:border-zinc-600 hover:text-white sm:text-sm"
                                >
                                    Abrir na fonte
                                </a>
                            )}
                        </div>
                    </div>
                </section>

                {libraryEntry && tracking && (
                    <section
                        aria-labelledby="tracking-heading"
                        className="rounded-xl border border-zinc-800 bg-zinc-900/50 p-4 sm:p-5"
                    >
                        <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
                            <div>
                                <div className="flex flex-wrap items-center gap-2">
                                    <h2 id="tracking-heading" className="text-base font-semibold text-white">
                                        Acompanhamento &amp; Releases
                                    </h2>
                                    <span
                                        className={`rounded-full px-2.5 py-0.5 text-[11px] font-medium ${
                                            tracking.trackingEnabled
                                                ? 'bg-emerald-500/15 text-emerald-300'
                                                : 'bg-zinc-800 text-zinc-400'
                                        }`}
                                    >
                                        {tracking.trackingEnabled ? 'Ativo' : 'Desativado'}
                                    </span>
                                    {tracking.pendingCount > 0 && (
                                        <span className="rounded-full bg-indigo-500/15 px-2.5 py-0.5 text-[11px] font-medium text-indigo-300">
                                            {tracking.pendingCount} pendente
                                            {tracking.pendingCount === 1 ? '' : 's'}
                                        </span>
                                    )}
                                </div>

                                <div className="mt-1.5 flex flex-wrap gap-x-4 gap-y-1 text-xs text-zinc-400">
                                    <span>
                                        Marco inicial:{' '}
                                        <strong className="font-medium text-zinc-200">
                                            {tracking.trackingInitialized
                                                ? (tracking.baselineChapterName ?? 'Desde o início')
                                                : 'Não configurado'}
                                        </strong>
                                    </span>
                                    {tracking.lastAcquiredChapterName && (
                                        <span>
                                            Último adquirido:{' '}
                                            <strong className="font-medium text-zinc-200">
                                                {tracking.lastAcquiredChapterName}
                                            </strong>
                                        </span>
                                    )}
                                    {tracking.latestAvailableChapterName && (
                                        <span>
                                            Último disponível:{' '}
                                            <strong className="font-medium text-zinc-200">
                                                {tracking.latestAvailableChapterName}
                                            </strong>
                                        </span>
                                    )}
                                    <span>
                                        Última verificação:{' '}
                                        {tracking.lastCheckedAt
                                            ? new Date(tracking.lastCheckedAt).toLocaleString('pt-BR')
                                            : 'Ainda não verificada'}
                                    </span>
                                </div>
                            </div>

                            <div className="flex flex-wrap items-center gap-2">
                                <button
                                    type="button"
                                    disabled={trackingBusy}
                                    onClick={handleRefreshMangaChapters}
                                    className="cursor-pointer rounded-lg border border-zinc-700 bg-zinc-800 px-3 py-1.5 text-xs font-medium text-zinc-200 transition hover:bg-zinc-700 disabled:opacity-50"
                                >
                                    Atualizar capítulos
                                </button>
                                <button
                                    type="button"
                                    disabled={trackingBusy}
                                    onClick={handleToggleTracking}
                                    className="cursor-pointer rounded-lg border border-zinc-700 bg-zinc-900 px-3 py-1.5 text-xs font-medium text-zinc-300 transition hover:bg-zinc-800 disabled:opacity-50"
                                >
                                    {tracking.trackingEnabled ? 'Desativar' : 'Ativar'}
                                </button>
                            </div>
                        </div>

                        {tracking.lastError && (
                            <p className="mt-3 rounded-lg border border-rose-500/30 bg-rose-500/10 px-3 py-2 text-xs text-rose-200">
                                Última falha de atualização: {tracking.lastError}
                            </p>
                        )}

                        <div className="mt-3 flex flex-wrap items-center gap-2 border-t border-zinc-800/80 pt-3">
                            <select
                                aria-label="Selecionar capítulo marco inicial"
                                value={
                                    selectedBaselineId ||
                                    (tracking.baselineChapterId ? String(tracking.baselineChapterId) : '')
                                }
                                onChange={(e) => setSelectedBaselineId(e.target.value)}
                                className="min-w-48 flex-1 rounded-md border border-zinc-700 bg-zinc-950 px-2.5 py-1.5 text-xs text-zinc-100 focus:border-indigo-500 focus:outline-none sm:max-w-xs"
                            >
                                <option value="">Selecione o marco inicial...</option>
                                {tracking.localChapters.map((ch) => (
                                    <option key={ch.id} value={String(ch.id)}>
                                        {ch.name}
                                    </option>
                                ))}
                            </select>
                            <button
                                type="button"
                                disabled={
                                    trackingBusy ||
                                    !(
                                        selectedBaselineId ||
                                        (tracking.baselineChapterId ? String(tracking.baselineChapterId) : '')
                                    )
                                }
                                onClick={() => handleBaselineChange('chapter')}
                                className="cursor-pointer rounded-md bg-zinc-100 px-2.5 py-1.5 text-xs font-medium text-zinc-950 transition hover:bg-white disabled:opacity-40"
                            >
                                Aplicar marco
                            </button>
                            <button
                                type="button"
                                disabled={trackingBusy}
                                onClick={() => handleBaselineChange('all_current')}
                                className="cursor-pointer rounded-md border border-zinc-700 bg-zinc-900 px-2.5 py-1.5 text-xs text-zinc-200 transition hover:bg-zinc-800"
                            >
                                Considerar todos atuais
                            </button>
                            <button
                                type="button"
                                disabled={trackingBusy}
                                onClick={() => handleBaselineChange('from_beginning')}
                                className="cursor-pointer rounded-md border border-zinc-700 bg-zinc-900 px-2.5 py-1.5 text-xs text-zinc-200 transition hover:bg-zinc-800"
                            >
                                Desde o início
                            </button>
                            {tracking.suggestedBaselineChapterId && (
                                <button
                                    type="button"
                                    disabled={trackingBusy}
                                    onClick={() => handleBaselineChange('last_acquired')}
                                    className="cursor-pointer rounded-md border border-indigo-500/40 bg-indigo-500/10 px-2.5 py-1.5 text-xs text-indigo-200 transition hover:bg-indigo-500/20"
                                >
                                    Usar último adquirido ({tracking.suggestedBaselineChapterName})
                                </button>
                            )}
                        </div>
                    </section>
                )}

                <section aria-labelledby="chapters-heading" className="flex flex-col gap-3">
                    <div className="flex flex-wrap items-center justify-between gap-2">
                        <h2 id="chapters-heading" className="text-base font-semibold text-white sm:text-lg">
                            Capítulos disponíveis
                            {chapters && !chapters.error && (
                                <span className="ml-2 text-xs font-normal text-zinc-400">
                                    ({chapters.items.length})
                                </span>
                            )}
                        </h2>

                        {chapters && !chapters.error && chapters.items.length > 0 && (
                            <div className="flex flex-wrap items-center gap-2">
                                {downloadableChapters.length > 0 && (
                                    <button
                                        type="button"
                                        onClick={() =>
                                            setSelectedChapters(
                                                selectedChapters.length === downloadableChapters.length
                                                    ? []
                                                    : downloadableChapters.map((ch) => ch.remote_id),
                                            )
                                        }
                                        className="rounded-md border border-zinc-800 bg-zinc-900 px-2.5 py-1 text-xs text-zinc-300 hover:border-zinc-700 hover:text-white"
                                    >
                                        {selectedChapters.length === downloadableChapters.length
                                            ? 'Desmarcar todos'
                                            : 'Selecionar pendentes'}
                                    </button>
                                )}

                                {selectedChapters.length > 0 && (
                                    <button
                                        type="button"
                                        disabled={submittingDownload}
                                        onClick={() => enqueueChapters(selectedChapters)}
                                        className="rounded-md bg-indigo-500 px-3 py-1 text-xs font-medium text-white hover:bg-indigo-400 disabled:opacity-60"
                                    >
                                        {submittingDownload
                                            ? 'Enfileirando...'
                                            : `Baixar selecionados (${selectedChapters.length})`}
                                    </button>
                                )}
                            </div>
                        )}
                    </div>

                    <Deferred data="chapters" fallback={<ChaptersSkeleton />}>
                        {chapters?.error ? (
                            <StatePanel
                                tone="error"
                                title="Erro ao carregar capítulos"
                                description={chapters.error}
                                action={
                                    <button
                                        type="button"
                                        onClick={() => router.reload({ only: ['chapters'] })}
                                        className="rounded-lg border border-rose-400/40 bg-rose-500/20 px-3.5 py-1.5 text-xs font-medium text-rose-100 hover:bg-rose-500/30"
                                    >
                                        Tentar novamente
                                    </button>
                                }
                            />
                        ) : chapters && chapters.items.length === 0 ? (
                            <StatePanel
                                title="Nenhum capítulo encontrado"
                                description="A fonte não retornou capítulos para esta obra."
                            />
                        ) : (
                            <ul className="divide-y divide-zinc-800/80 overflow-hidden rounded-xl border border-zinc-800 bg-zinc-900/60">
                                {chapters?.items.map((chapter) => {
                                    const uploadLabel = formatUploadDate(chapter.uploaded_at_ms);
                                    const dlState = chapterDownloads[chapter.external_id];
                                    const isDownloaded = dlState?.status === 'completed';
                                    const isBusy = dlState?.status === 'pending' || dlState?.status === 'downloading';
                                    const canQueue = !isDownloaded && !isBusy;
                                    const isSelected = selectedChapters.includes(chapter.remote_id);

                                    return (
                                        <li
                                            key={chapter.remote_id}
                                            className="flex flex-wrap items-center justify-between gap-2 px-3.5 py-2.5 text-sm transition hover:bg-zinc-900"
                                        >
                                            <div className="flex min-w-0 flex-1 items-center gap-3">
                                                <input
                                                    type="checkbox"
                                                    aria-label={`Selecionar ${chapter.name} para download`}
                                                    disabled={!canQueue}
                                                    checked={isSelected}
                                                    onChange={() => toggleChapterSelection(chapter.remote_id)}
                                                    className="size-4 shrink-0 rounded border-zinc-700 bg-zinc-950 accent-indigo-500 disabled:opacity-30"
                                                />

                                                {isDownloaded && dlState?.downloadId && (
                                                    <a
                                                        href={`/downloads/${dlState.downloadId}/file`}
                                                        className="rounded-md bg-emerald-600 px-2.5 py-1 text-xs font-medium text-white transition hover:bg-emerald-500"
                                                    >
                                                        Baixar CBZ
                                                    </a>
                                                )}

                                                <Link
                                                    href={`/mangas/${manga.remoteId}/chapters/${chapter.remote_id}`}
                                                    className="group min-w-0 flex-1"
                                                >
                                                    <p className="truncate font-medium text-zinc-100 group-hover:text-indigo-300">
                                                        {chapter.name}
                                                    </p>
                                                    <div className="mt-0.5 flex flex-wrap items-center gap-2 text-xs text-zinc-400">
                                                        {chapter.chapter_number !== null && (
                                                            <span>Cap. {chapter.chapter_number}</span>
                                                        )}
                                                        {chapter.scanlator && <span>· {chapter.scanlator}</span>}
                                                        {chapter.page_count !== null && (
                                                            <span>· {chapter.page_count} págs.</span>
                                                        )}
                                                    </div>
                                                </Link>
                                            </div>

                                            <div className="flex shrink-0 items-center gap-2">
                                                {uploadLabel && (
                                                    <time className="hidden text-xs text-zinc-500 sm:inline">
                                                        {uploadLabel}
                                                    </time>
                                                )}

                                                {dlState ? (
                                                    <Link
                                                        href="/downloads"
                                                        className={`rounded border px-2 py-0.5 text-[11px] font-medium ${
                                                            isDownloaded
                                                                ? 'border-emerald-500/40 bg-emerald-500/15 text-emerald-300'
                                                                : isBusy
                                                                  ? 'border-indigo-500/40 bg-indigo-500/20 text-indigo-200'
                                                                  : 'border-rose-500/40 bg-rose-500/15 text-rose-200'
                                                        }`}
                                                    >
                                                        {dlState.status === 'downloading' && dlState.totalPages > 0
                                                            ? `Baixando ${dlState.downloadedPages}/${dlState.totalPages}`
                                                            : DOWNLOAD_STATUS_LABELS[dlState.status]}
                                                    </Link>
                                                ) : null}

                                                {canQueue && (
                                                    <button
                                                        type="button"
                                                        disabled={submittingDownload}
                                                        onClick={() => enqueueChapters([chapter.remote_id])}
                                                        className="rounded-md border border-zinc-700 bg-zinc-800/80 px-2.5 py-1 text-xs font-medium text-zinc-200 transition hover:border-indigo-400/60 hover:text-white disabled:opacity-50"
                                                    >
                                                        Baixar
                                                    </button>
                                                )}

                                                {isDownloaded && dlState?.downloadId && (
                                                    <a
                                                        href={`/downloads/${dlState.downloadId}/file`}
                                                        className="rounded-md bg-emerald-600 px-2.5 py-1 text-xs font-medium text-white transition hover:bg-emerald-500"
                                                    >
                                                        Baixar CBZ
                                                    </a>
                                                )}

                                                <Link
                                                    href={`/mangas/${manga.remoteId}/chapters/${chapter.remote_id}`}
                                                    className="rounded-md border border-zinc-700 bg-zinc-800/80 px-2.5 py-1 text-xs font-medium text-zinc-200 transition hover:border-indigo-400/60 hover:bg-indigo-500/20 hover:text-indigo-200"
                                                >
                                                    Ler
                                                </Link>
                                            </div>
                                        </li>
                                    );
                                })}
                            </ul>
                        )}
                    </Deferred>
                </section>
            </div>
        </AppLayout>
    );
}
