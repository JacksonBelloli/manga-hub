import {
    PUBLICATION_STATUS_LABELS,
    TRACKING_STATUS_LABELS,
    type PublicationStatus,
    type TrackingStatus,
} from '../types/manga';

const PUBLICATION_STYLES: Record<PublicationStatus, string> = {
    ongoing: 'border-emerald-500/30 bg-emerald-500/15 text-emerald-300',
    completed: 'border-sky-500/30 bg-sky-500/15 text-sky-300',
    hiatus: 'border-amber-500/30 bg-amber-500/15 text-amber-300',
    cancelled: 'border-rose-500/30 bg-rose-500/15 text-rose-300',
    licensed: 'border-violet-500/30 bg-violet-500/15 text-violet-300',
    publishing_finished: 'border-sky-500/30 bg-sky-500/15 text-sky-300',
    unknown: 'border-zinc-700 bg-zinc-800/80 text-zinc-300',
};

const TRACKING_STYLES: Record<TrackingStatus, string> = {
    reading: 'border-indigo-500/40 bg-indigo-500/20 text-indigo-200',
    plan_to_read: 'border-zinc-700 bg-zinc-800/90 text-zinc-200',
    completed: 'border-emerald-500/40 bg-emerald-500/20 text-emerald-200',
    on_hold: 'border-amber-500/40 bg-amber-500/20 text-amber-200',
    dropped: 'border-rose-500/40 bg-rose-500/20 text-rose-200',
};

export function PublicationStatusBadge({ status }: { status: PublicationStatus }) {
    return (
        <span
            className={`inline-flex items-center rounded border px-1.5 py-0.5 text-[11px] font-medium ${PUBLICATION_STYLES[status]}`}
        >
            {PUBLICATION_STATUS_LABELS[status]}
        </span>
    );
}

export function TrackingStatusBadge({ status }: { status: TrackingStatus }) {
    return (
        <span
            className={`inline-flex items-center rounded border px-1.5 py-0.5 text-[11px] font-medium ${TRACKING_STYLES[status]}`}
        >
            {TRACKING_STATUS_LABELS[status]}
        </span>
    );
}
