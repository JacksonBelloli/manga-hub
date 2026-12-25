export type PublicationStatus =
    | 'ongoing'
    | 'completed'
    | 'hiatus'
    | 'cancelled'
    | 'licensed'
    | 'publishing_finished'
    | 'unknown';

export type TrackingStatus = 'reading' | 'plan_to_read' | 'completed' | 'on_hold' | 'dropped';

export const TRACKING_STATUS_OPTIONS: Array<{ value: TrackingStatus; label: string }> = [
    { value: 'reading', label: 'Lendo' },
    { value: 'plan_to_read', label: 'Planejo ler' },
    { value: 'completed', label: 'Concluído' },
    { value: 'on_hold', label: 'Em pausa' },
    { value: 'dropped', label: 'Abandonado' },
];

export const PUBLICATION_STATUS_LABELS: Record<PublicationStatus, string> = {
    ongoing: 'Em andamento',
    completed: 'Completo',
    hiatus: 'Em hiato',
    cancelled: 'Cancelado',
    licensed: 'Licenciado',
    publishing_finished: 'Publicação encerrada',
    unknown: 'Desconhecido',
};

export const TRACKING_STATUS_LABELS: Record<TrackingStatus, string> = {
    reading: 'Lendo',
    plan_to_read: 'Planejo ler',
    completed: 'Concluído',
    on_hold: 'Em pausa',
    dropped: 'Abandonado',
};

export interface SourceOption {
    externalId: string;
    name: string;
    lang: string;
    isEnabled: boolean;
    supportsLatest: boolean;
}

export interface CatalogCard {
    remoteId: string;
    externalId: string;
    title: string;
    sourceExternalId: string;
    sourceName: string;
    author: string | null;
    description: string | null;
    status: PublicationStatus;
    coverUrl: string | null;
    inLibrary: boolean;
}

export interface SourceSearchFailure {
    source_external_id: string;
    reason: string;
}

export interface CatalogResults {
    items: CatalogCard[];
    page: number;
    hasNextPage: boolean;
    failures: SourceSearchFailure[];
    searchedSourceCount: number;
    truncatedSources: boolean;
}

export interface MangaDetail {
    remoteId: string;
    externalId: string;
    title: string;
    sourceExternalId: string;
    sourceName: string;
    author: string | null;
    artist: string | null;
    description: string | null;
    genres: string[];
    status: PublicationStatus;
    sourceUrl: string | null;
    coverUrl: string | null;
}

export interface LibraryState {
    entryId: number;
    trackingStatus: TrackingStatus;
}

export interface RemoteChapter {
    remote_id: string;
    external_id: string;
    name: string;
    chapter_number: number | null;
    scanlator: string | null;
    uploaded_at_ms: number | null;
    source_order: number;
    page_count: number | null;
}

export interface ChaptersPayload {
    items: RemoteChapter[];
    error: string | null;
}

export interface LibraryItem {
    entryId: number;
    mangaId: number;
    remoteId: string | null;
    title: string;
    sourceName: string;
    coverUrl: string | null;
    publicationStatus: PublicationStatus;
    trackingStatus: TrackingStatus;
    trackingEnabled: boolean;
    trackingConfigured: boolean;
    pendingReleasesCount: number;
    addedAt: string;
    lastUpdatedAt: string | null;
}

export interface StatusCounts {
    all: number;
    reading: number;
    planToRead: number;
    completed: number;
    onHold: number;
    dropped: number;
}

export interface ProviderHealth {
    provider: string;
    reachable: boolean;
    version: string | null;
    build_type: string | null;
}

export interface RemoteExtension {
    provider: string;
    pkg_name: string;
    name: string;
    lang: string;
    version: string | null;
    is_installed: boolean;
    is_obsolete: boolean;
    has_update: boolean;
    icon_path: string | null;
}

export interface SourceItem {
    id: number;
    provider: string;
    externalId: string;
    name: string;
    lang: string;
    isEnabled: boolean;
    isNsfw: boolean;
    supportsLatest: boolean;
}

export type DownloadStatus = 'pending' | 'downloading' | 'completed' | 'failed' | 'cancelled';

export const DOWNLOAD_STATUS_LABELS: Record<DownloadStatus, string> = {
    pending: 'Pendente',
    downloading: 'Baixando',
    completed: 'Concluído',
    failed: 'Falhou',
    cancelled: 'Cancelado',
};

export interface ChapterDownloadState {
    downloadId: number;
    status: DownloadStatus;
    downloadedPages: number;
    totalPages: number;
    fileSizeBytes: number | null;
}

export interface DownloadItem {
    id: number;
    chapterId: number;
    chapterRemoteId: string | null;
    chapterName: string;
    chapterNumber: number | null;
    mangaId: number;
    mangaRemoteId: string | null;
    mangaTitle: string;
    mangaCoverUrl: string | null;
    sourceName: string;
    status: DownloadStatus;
    totalPages: number;
    downloadedPages: number;
    fileSizeBytes: number | null;
    attempts: number;
    errorMessage: string | null;
    completedAt: string | null;
    updatedAt: string;
}

export interface DownloadCounts {
    all: number;
    active: number;
    completed: number;
    failed: number;
    cancelled: number;
}

export interface StorageUsage {
    usedBytes: number;
    maxBytes: number;
}

export interface ReleaseChapterOption {
    id: number;
    name: string;
    chapterNumber: number | null;
}

export interface PendingReleaseChapter {
    chapterId: number;
    remoteId: string | null;
    name: string;
    chapterNumber: number | null;
    scanlator: string | null;
    pageCount: number | null;
    releaseAt: string;
    cbzReady: boolean;
    downloadId: number | null;
    downloadStatus: DownloadStatus | null;
    fileSizeBytes: number | null;
}

export interface ReleaseMangaGroup {
    entryId: number;
    mangaId: number;
    mangaRemoteId: string | null;
    title: string;
    coverUrl: string | null;
    sourceName: string;
    trackingStatus: TrackingStatus;
    trackingEnabled: boolean;
    trackingInitialized: boolean;
    baselineChapterId: number | null;
    baselineChapterName: string | null;
    lastAcquiredChapterName: string | null;
    lastAcquiredAt: string | null;
    latestAvailableChapterName: string | null;
    suggestedBaselineChapterId: number | null;
    suggestedBaselineChapterName: string | null;
    pendingCount: number;
    lastCheckedAt: string | null;
    lastSuccessfulCheckAt: string | null;
    nextCheckAt: string | null;
    consecutiveFailures: number;
    lastError: string | null;
    availableChapters: ReleaseChapterOption[];
    pendingChapters: PendingReleaseChapter[];
}

export interface ReleasesSummary {
    totalLibraryCount: number;
    trackedCount: number;
    disabledCount: number;
    unconfiguredCount: number;
    failedCount: number;
    updatedMangaCount: number;
    pendingChaptersCount: number;
    lastCheckedAt: string | null;
    checkIntervalMinutes: number;
    releasesEnabled: boolean;
}

export interface MangaTrackingInfo {
    entryId: number;
    mangaId: number;
    trackingEnabled: boolean;
    trackingInitialized: boolean;
    baselineChapterId: number | null;
    baselineChapterName: string | null;
    lastAcquiredChapterName: string | null;
    lastAcquiredAt: string | null;
    latestAvailableChapterName: string | null;
    pendingCount: number;
    lastCheckedAt: string | null;
    lastSuccessfulCheckAt: string | null;
    lastError: string | null;
    suggestedBaselineChapterId: number | null;
    suggestedBaselineChapterName: string | null;
    localChapters: ReleaseChapterOption[];
}
