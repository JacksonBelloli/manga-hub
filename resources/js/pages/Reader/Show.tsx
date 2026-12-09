import { Head, Link, router, usePage } from '@inertiajs/react';
import { useCallback, useEffect, useRef, useState } from 'react';

import StatePanel from '../../components/StatePanel';
import type { SharedProps } from '../../types/auth';

type ReadingMode = 'vertical' | 'horizontal';
type FitMode = 'width' | 'height' | 'original';

interface ReaderManga {
    remoteId: string;
    title: string;
    sourceName: string;
}

interface ReaderChapter {
    remoteId: string;
    name: string;
    chapterNumber: number | null;
    scanlator: string | null;
    sourceOrder: number;
    pageCount: number;
}

interface AdjacentChapter {
    remoteId: string;
    name: string;
    chapterNumber: number | null;
}

interface Props {
    manga: ReaderManga | null;
    chapter: ReaderChapter | null;
    pages: string[];
    previousChapter: AdjacentChapter | null;
    nextChapter: AdjacentChapter | null;
    providerError: string | null;
}

interface ReaderPrefs {
    mode: ReadingMode;
    fit: FitMode;
    centered: boolean;
}

const PREFS_STORAGE_KEY = 'mangahub.reader.prefs';

function imageClasses(fit: FitMode, centered: boolean): string {
    const align = centered ? 'mx-auto' : '';
    switch (fit) {
        case 'width':
            return `block h-auto w-full max-w-4xl select-none ${align}`;
        case 'height':
            return `block max-h-[calc(100dvh-1rem)] w-auto max-w-full object-contain select-none ${align}`;
        case 'original':
            return `block h-auto w-auto max-w-none select-none ${align}`;
    }
}

interface ReaderPageImageProps {
    src: string;
    index: number;
    total: number;
    fit: FitMode;
    centered: boolean;
    eager?: boolean;
    highPriority?: boolean;
}

function ReaderPageImage({
    src,
    index,
    total,
    fit,
    centered,
    eager = false,
    highPriority = false,
}: ReaderPageImageProps) {
    const [status, setStatus] = useState<'loading' | 'loaded' | 'error'>('loading');
    const [attempt, setAttempt] = useState(0);

    useEffect(() => {
        setStatus('loading');
        setAttempt(0);
    }, [src]);

    const resolvedSrc = attempt === 0 ? src : `${src}?retry=${attempt}`;

    if (status === 'error') {
        return (
            <div
                role="alert"
                className="mx-auto my-4 flex min-h-64 w-full max-w-xl flex-col items-center justify-center gap-3 rounded-lg border border-zinc-800 bg-zinc-900/90 p-6 text-center"
            >
                <p className="text-sm font-medium text-zinc-200">
                    Falha ao carregar a página {index + 1} de {total}
                </p>
                <button
                    type="button"
                    onClick={(event) => {
                        event.stopPropagation();
                        setStatus('loading');
                        setAttempt((value) => value + 1);
                    }}
                    className="rounded-lg bg-indigo-500 px-3.5 py-1.5 text-xs font-medium text-white hover:bg-indigo-400"
                >
                    Tentar novamente
                </button>
            </div>
        );
    }

    return (
        <div
            className={`relative w-full ${fit === 'original' ? 'overflow-x-auto' : ''} ${
                centered ? 'flex justify-center' : ''
            }`}
        >
            {status === 'loading' && (
                <div
                    aria-hidden="true"
                    className="flex min-h-72 w-full max-w-3xl items-center justify-center bg-zinc-900/70 text-xs text-zinc-500"
                >
                    Carregando página {index + 1}...
                </div>
            )}

            <img
                key={resolvedSrc}
                src={resolvedSrc}
                alt={`Página ${index + 1} de ${total}`}
                loading={eager ? undefined : 'lazy'}
                fetchPriority={highPriority ? 'high' : undefined}
                decoding="async"
                onLoad={() => setStatus('loaded')}
                onError={() => setStatus('error')}
                className={`${imageClasses(fit, centered)} ${status === 'loading' ? 'sr-only' : ''}`}
            />
        </div>
    );
}

export default function ReaderShow({ manga, chapter, pages, previousChapter, nextChapter, providerError }: Props) {
    const { name: appName } = usePage<SharedProps>().props;
    const [mode, setMode] = useState<ReadingMode>('vertical');
    const [fit, setFit] = useState<FitMode>('width');
    const [centered, setCentered] = useState(true);
    const [showHud, setShowHud] = useState(true);
    const [currentPage, setCurrentPage] = useState(0);
    const pageRefs = useRef<Array<HTMLDivElement | null>>([]);

    useEffect(() => {
        try {
            const raw = window.localStorage.getItem(PREFS_STORAGE_KEY);
            if (!raw) return;
            const parsed = JSON.parse(raw) as Partial<ReaderPrefs>;
            if (parsed.mode === 'vertical' || parsed.mode === 'horizontal') {
                setMode(parsed.mode);
            }
            if (parsed.fit === 'width' || parsed.fit === 'height' || parsed.fit === 'original') {
                setFit(parsed.fit);
            }
            if (typeof parsed.centered === 'boolean') {
                setCentered(parsed.centered);
            }
        } catch {
            // Ignore invalid stored preferences.
        }
    }, []);

    useEffect(() => {
        try {
            const prefs: ReaderPrefs = { mode, fit, centered };
            window.localStorage.setItem(PREFS_STORAGE_KEY, JSON.stringify(prefs));
        } catch {
            // Ignore storage quota or private mode errors.
        }
    }, [mode, fit, centered]);

    useEffect(() => {
        setCurrentPage(0);
        window.scrollTo({ top: 0 });
    }, [chapter?.remoteId]);

    const pageCount = pages.length;

    const goToPage = useCallback(
        (targetIndex: number) => {
            if (pageCount === 0) return;
            const clamped = Math.max(0, Math.min(pageCount - 1, targetIndex));
            setCurrentPage(clamped);

            if (mode === 'vertical') {
                pageRefs.current[clamped]?.scrollIntoView({ behavior: 'smooth', block: 'start' });
            } else {
                window.scrollTo({ top: 0 });
            }
        },
        [mode, pageCount],
    );

    // Preload only the single next page in horizontal mode to keep RAM and bandwidth low.
    useEffect(() => {
        if (mode !== 'horizontal') return;
        const nextUrl = pages[currentPage + 1];
        if (!nextUrl) return;
        const preload = new Image();
        preload.src = nextUrl;
    }, [mode, currentPage, pages]);

    // Track current visible page while scrolling in vertical mode.
    useEffect(() => {
        if (mode !== 'vertical' || pageCount === 0) return;

        const observer = new IntersectionObserver(
            (entries) => {
                let bestIndex: number | null = null;
                let bestRatio = 0;

                for (const entry of entries) {
                    if (!entry.isIntersecting) continue;
                    const idxAttr = entry.target.getAttribute('data-page-index');
                    if (idxAttr === null) continue;
                    const idx = Number.parseInt(idxAttr, 10);
                    if (!Number.isNaN(idx) && entry.intersectionRatio >= bestRatio) {
                        bestRatio = entry.intersectionRatio;
                        bestIndex = idx;
                    }
                }

                if (bestIndex !== null) {
                    setCurrentPage(bestIndex);
                }
            },
            { threshold: [0.25, 0.5, 0.75] },
        );

        for (const node of pageRefs.current) {
            if (node) observer.observe(node);
        }

        return () => observer.disconnect();
    }, [mode, pageCount, chapter?.remoteId]);

    // Keyboard navigation for desktop reading.
    useEffect(() => {
        function handleKeyDown(event: KeyboardEvent) {
            if (
                event.target instanceof HTMLInputElement ||
                event.target instanceof HTMLSelectElement ||
                event.target instanceof HTMLTextAreaElement
            ) {
                return;
            }

            if (event.key === 'h' || event.key === 'H' || event.key === 'Escape') {
                setShowHud((visible) => !visible);
                return;
            }

            if (mode !== 'horizontal' || pageCount === 0) return;

            if (event.key === 'ArrowRight' || event.key === ' ') {
                event.preventDefault();
                if (currentPage < pageCount - 1) {
                    goToPage(currentPage + 1);
                } else if (nextChapter && manga) {
                    router.get(`/mangas/${manga.remoteId}/chapters/${nextChapter.remoteId}`);
                }
            } else if (event.key === 'ArrowLeft') {
                event.preventDefault();
                if (currentPage > 0) {
                    goToPage(currentPage - 1);
                } else if (previousChapter && manga) {
                    router.get(`/mangas/${manga.remoteId}/chapters/${previousChapter.remoteId}`);
                }
            }
        }

        window.addEventListener('keydown', handleKeyDown);
        return () => window.removeEventListener('keydown', handleKeyDown);
    }, [mode, pageCount, currentPage, goToPage, nextChapter, previousChapter, manga]);

    if (providerError || !manga || !chapter) {
        return (
            <>
                <Head title={`Leitor · ${appName}`} />
                <div className="flex min-h-screen items-center justify-center bg-zinc-950 px-4 text-zinc-100">
                    <div className="w-full max-w-lg">
                        <StatePanel
                            tone="error"
                            title="Não foi possível carregar este capítulo"
                            description={providerError ?? 'Capítulo indisponível no momento.'}
                            action={
                                <Link
                                    href={manga ? `/mangas/${manga.remoteId}` : '/catalog'}
                                    className="rounded-lg bg-indigo-500 px-4 py-2 text-xs font-medium text-white hover:bg-indigo-400"
                                >
                                    {manga ? 'Voltar para os detalhes' : 'Voltar ao catálogo'}
                                </Link>
                            }
                        />
                    </div>
                </div>
            </>
        );
    }

    const progressPercent = pageCount > 0 ? Math.round(((currentPage + 1) / pageCount) * 100) : 0;

    return (
        <>
            <Head title={`${chapter.name} · ${manga.title} · ${appName}`} />

            <div className="min-h-screen bg-black text-zinc-100">
                {/* Subtle progress line always visible at top */}
                <div aria-hidden="true" className="fixed inset-x-0 top-0 z-40 h-0.5 bg-zinc-900">
                    <div
                        className="h-full bg-indigo-500 transition-[width] duration-150"
                        style={{ width: `${progressPercent}%` }}
                    />
                </div>

                {/* Collapsible minimal top HUD */}
                {showHud && (
                    <header className="fixed inset-x-0 top-0.5 z-30 border-b border-zinc-800/80 bg-zinc-950/92 backdrop-blur">
                        <div className="mx-auto flex max-w-6xl flex-wrap items-center justify-between gap-2 px-3 py-2 sm:px-4">
                            <div className="flex min-w-0 items-center gap-2.5">
                                <Link
                                    href={`/mangas/${manga.remoteId}`}
                                    className="shrink-0 rounded-md border border-zinc-800 bg-zinc-900 px-2.5 py-1 text-xs font-medium text-zinc-200 hover:border-zinc-700 hover:text-white"
                                >
                                    ← Detalhes
                                </Link>
                                <div className="min-w-0">
                                    <p className="truncate text-xs font-semibold text-white sm:text-sm">
                                        {manga.title}
                                    </p>
                                    <p className="truncate text-[11px] text-zinc-400">
                                        {chapter.name}
                                        {chapter.scanlator ? ` · ${chapter.scanlator}` : ''}
                                    </p>
                                </div>
                            </div>

                            <div className="flex flex-wrap items-center gap-1.5">
                                <div
                                    role="group"
                                    aria-label="Modo de leitura"
                                    className="inline-flex overflow-hidden rounded-md border border-zinc-800 bg-zinc-900 text-xs"
                                >
                                    <button
                                        type="button"
                                        onClick={() => setMode('vertical')}
                                        aria-pressed={mode === 'vertical'}
                                        className={
                                            mode === 'vertical'
                                                ? 'bg-indigo-500 px-2.5 py-1 font-medium text-white'
                                                : 'px-2.5 py-1 text-zinc-400 hover:text-zinc-100'
                                        }
                                    >
                                        Vertical
                                    </button>
                                    <button
                                        type="button"
                                        onClick={() => setMode('horizontal')}
                                        aria-pressed={mode === 'horizontal'}
                                        className={
                                            mode === 'horizontal'
                                                ? 'bg-indigo-500 px-2.5 py-1 font-medium text-white'
                                                : 'px-2.5 py-1 text-zinc-400 hover:text-zinc-100'
                                        }
                                    >
                                        Horizontal
                                    </button>
                                </div>

                                <label htmlFor="reader-fit" className="sr-only">
                                    Ajuste de imagem
                                </label>
                                <select
                                    id="reader-fit"
                                    value={fit}
                                    onChange={(event) => setFit(event.target.value as FitMode)}
                                    className="rounded-md border border-zinc-800 bg-zinc-900 px-2 py-1 text-xs text-zinc-200 focus:border-indigo-400 focus:outline-none"
                                >
                                    <option value="width">Ajustar à largura</option>
                                    <option value="height">Ajustar à altura</option>
                                    <option value="original">Original</option>
                                </select>

                                <button
                                    type="button"
                                    onClick={() => setCentered((value) => !value)}
                                    aria-pressed={centered}
                                    className={
                                        centered
                                            ? 'rounded-md border border-indigo-500/40 bg-indigo-500/20 px-2 py-1 text-xs font-medium text-indigo-200'
                                            : 'rounded-md border border-zinc-800 bg-zinc-900 px-2 py-1 text-xs text-zinc-400 hover:text-zinc-100'
                                    }
                                >
                                    Centralizar
                                </button>

                                <button
                                    type="button"
                                    onClick={() => setShowHud(false)}
                                    className="rounded-md border border-zinc-800 bg-zinc-900 px-2 py-1 text-xs text-zinc-400 hover:text-zinc-100"
                                    title="Ocultar barra (H)"
                                >
                                    Ocultar
                                </button>
                            </div>
                        </div>
                    </header>
                )}

                {/* Reading Surface */}
                <main className={showHud ? 'pt-14 pb-16' : 'py-1'}>
                    {pageCount === 0 ? (
                        <div className="mx-auto max-w-lg px-4 py-12">
                            <StatePanel
                                title="Nenhuma página encontrada"
                                description="A fonte não retornou páginas para este capítulo."
                                action={
                                    <Link
                                        href={`/mangas/${manga.remoteId}`}
                                        className="rounded-lg bg-indigo-500 px-4 py-2 text-xs font-medium text-white hover:bg-indigo-400"
                                    >
                                        Voltar para os detalhes
                                    </Link>
                                }
                            />
                        </div>
                    ) : mode === 'vertical' ? (
                        <div
                            onClick={() => setShowHud((visible) => !visible)}
                            className="flex flex-col items-stretch gap-1"
                        >
                            {pages.map((src, index) => (
                                <div
                                    key={src}
                                    data-page-index={index}
                                    ref={(node) => {
                                        pageRefs.current[index] = node;
                                    }}
                                >
                                    <ReaderPageImage
                                        src={src}
                                        index={index}
                                        total={pageCount}
                                        fit={fit}
                                        centered={centered}
                                        eager={index < 2}
                                        highPriority={index === 0}
                                    />
                                </div>
                            ))}

                            {/* End-of-chapter quick navigation */}
                            <footer
                                onClick={(event) => event.stopPropagation()}
                                className="mx-auto my-6 flex w-full max-w-xl flex-wrap items-center justify-between gap-2 rounded-xl border border-zinc-800 bg-zinc-950 p-4"
                            >
                                {previousChapter ? (
                                    <Link
                                        href={`/mangas/${manga.remoteId}/chapters/${previousChapter.remoteId}`}
                                        className="rounded-lg border border-zinc-700 bg-zinc-900 px-3 py-2 text-xs font-medium text-zinc-200 hover:border-zinc-600 hover:text-white"
                                    >
                                        ← {previousChapter.name}
                                    </Link>
                                ) : (
                                    <span className="text-xs text-zinc-500">Primeiro capítulo</span>
                                )}

                                <Link
                                    href={`/mangas/${manga.remoteId}`}
                                    className="rounded-lg border border-zinc-800 px-3 py-2 text-xs text-zinc-300 hover:text-white"
                                >
                                    Lista de capítulos
                                </Link>

                                {nextChapter ? (
                                    <Link
                                        href={`/mangas/${manga.remoteId}/chapters/${nextChapter.remoteId}`}
                                        className="rounded-lg bg-indigo-500 px-3 py-2 text-xs font-medium text-white hover:bg-indigo-400"
                                    >
                                        {nextChapter.name} →
                                    </Link>
                                ) : (
                                    <span className="text-xs text-zinc-500">Último capítulo</span>
                                )}
                            </footer>
                        </div>
                    ) : (
                        <div className="relative flex min-h-[calc(100dvh-0.5rem)] w-full items-center justify-center">
                            <ReaderPageImage
                                src={pages[currentPage]}
                                index={currentPage}
                                total={pageCount}
                                fit={fit}
                                centered={centered}
                                eager
                                highPriority
                            />

                            {/* Click/tap zones: left = prev, center = toggle HUD, right = next */}
                            <button
                                type="button"
                                aria-label="Página anterior"
                                onClick={() => {
                                    if (currentPage > 0) {
                                        goToPage(currentPage - 1);
                                    } else if (previousChapter) {
                                        router.get(`/mangas/${manga.remoteId}/chapters/${previousChapter.remoteId}`);
                                    }
                                }}
                                className="fixed inset-y-14 left-0 z-20 w-1/4 cursor-w-resize bg-transparent focus:outline-none"
                            />
                            <button
                                type="button"
                                aria-label={showHud ? 'Ocultar controles' : 'Mostrar controles'}
                                onClick={() => setShowHud((visible) => !visible)}
                                className="fixed inset-y-14 left-1/4 z-20 w-1/2 cursor-pointer bg-transparent focus:outline-none"
                            />
                            <button
                                type="button"
                                aria-label="Próxima página"
                                onClick={() => {
                                    if (currentPage < pageCount - 1) {
                                        goToPage(currentPage + 1);
                                    } else if (nextChapter) {
                                        router.get(`/mangas/${manga.remoteId}/chapters/${nextChapter.remoteId}`);
                                    }
                                }}
                                className="fixed inset-y-14 right-0 z-20 w-1/4 cursor-e-resize bg-transparent focus:outline-none"
                            />
                        </div>
                    )}
                </main>

                {/* Minimal corner page pill when HUD is hidden */}
                {!showHud && pageCount > 0 && (
                    <button
                        type="button"
                        onClick={() => setShowHud(true)}
                        className="fixed right-3 bottom-3 z-30 rounded-full border border-zinc-800 bg-zinc-950/85 px-2.5 py-1 text-[11px] font-medium text-zinc-300 backdrop-blur hover:text-white"
                    >
                        {currentPage + 1} / {pageCount}
                    </button>
                )}

                {/* Collapsible minimal bottom HUD */}
                {showHud && pageCount > 0 && (
                    <nav
                        aria-label="Controles de leitura"
                        className="fixed inset-x-0 bottom-0 z-30 border-t border-zinc-800/80 bg-zinc-950/92 backdrop-blur"
                    >
                        <div className="mx-auto flex max-w-6xl flex-wrap items-center justify-between gap-2 px-3 py-2 sm:px-4">
                            <div className="flex items-center gap-1.5">
                                {previousChapter ? (
                                    <Link
                                        href={`/mangas/${manga.remoteId}/chapters/${previousChapter.remoteId}`}
                                        className="rounded-md border border-zinc-800 bg-zinc-900 px-2.5 py-1 text-xs font-medium text-zinc-200 hover:border-zinc-700 hover:text-white"
                                    >
                                        ← Cap. ant.
                                    </Link>
                                ) : (
                                    <span className="rounded-md border border-zinc-900 px-2.5 py-1 text-xs text-zinc-600">
                                        ← Cap. ant.
                                    </span>
                                )}

                                {nextChapter ? (
                                    <Link
                                        href={`/mangas/${manga.remoteId}/chapters/${nextChapter.remoteId}`}
                                        className="rounded-md border border-zinc-800 bg-zinc-900 px-2.5 py-1 text-xs font-medium text-zinc-200 hover:border-zinc-700 hover:text-white"
                                    >
                                        Próx. cap. →
                                    </Link>
                                ) : (
                                    <span className="rounded-md border border-zinc-900 px-2.5 py-1 text-xs text-zinc-600">
                                        Próx. cap. →
                                    </span>
                                )}
                            </div>

                            <div className="flex items-center gap-2">
                                <button
                                    type="button"
                                    disabled={currentPage <= 0}
                                    onClick={() => goToPage(currentPage - 1)}
                                    className="rounded-md border border-zinc-800 bg-zinc-900 px-2.5 py-1 text-xs font-medium text-zinc-200 hover:border-zinc-700 disabled:opacity-40"
                                >
                                    Anterior
                                </button>

                                <label htmlFor="reader-page-select" className="sr-only">
                                    Ir para página
                                </label>
                                <select
                                    id="reader-page-select"
                                    value={currentPage}
                                    onChange={(event) => goToPage(Number.parseInt(event.target.value, 10))}
                                    className="rounded-md border border-zinc-800 bg-zinc-900 px-2 py-1 text-xs text-zinc-100 focus:border-indigo-400 focus:outline-none"
                                >
                                    {pages.map((_, idx) => (
                                        <option key={idx} value={idx}>
                                            Pág. {idx + 1} / {pageCount}
                                        </option>
                                    ))}
                                </select>

                                <button
                                    type="button"
                                    disabled={currentPage >= pageCount - 1}
                                    onClick={() => goToPage(currentPage + 1)}
                                    className="rounded-md border border-zinc-800 bg-zinc-900 px-2.5 py-1 text-xs font-medium text-zinc-200 hover:border-zinc-700 disabled:opacity-40"
                                >
                                    Próxima
                                </button>
                            </div>
                        </div>
                    </nav>
                )}
            </div>
        </>
    );
}
