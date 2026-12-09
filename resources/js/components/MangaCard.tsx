import { Link } from '@inertiajs/react';
import type { ReactNode } from 'react';

interface MangaCardProps {
    href: string | null;
    title: string;
    coverUrl: string | null;
    sourceName: string;
    subtitle?: string | null;
    badge?: ReactNode;
    topLeftBadge?: ReactNode;
    footer?: ReactNode;
    priority?: boolean;
}

export default function MangaCard({
    href,
    title,
    coverUrl,
    sourceName,
    subtitle,
    badge,
    topLeftBadge,
    footer,
    priority = false,
}: MangaCardProps) {
    return (
        <article className="manga-card group flex flex-col overflow-hidden rounded-lg border border-zinc-800/90 bg-zinc-900/90 transition hover:border-zinc-700">
            <div className="relative aspect-[2/3] w-full overflow-hidden bg-zinc-800">
                {coverUrl ? (
                    <img
                        src={coverUrl}
                        alt={`Capa de ${title}`}
                        loading={priority ? undefined : 'lazy'}
                        decoding="async"
                        className="size-full object-cover transition duration-200 group-hover:scale-[1.02]"
                    />
                ) : (
                    <div className="flex size-full items-center justify-center bg-zinc-800 px-3 text-center text-xs font-medium text-zinc-400">
                        {title}
                    </div>
                )}

                {topLeftBadge && <div className="absolute top-1.5 left-1.5">{topLeftBadge}</div>}

                <div className="pointer-events-none absolute inset-x-0 bottom-0 bg-gradient-to-t from-black/85 via-black/40 to-transparent px-2 pt-6 pb-1.5">
                    <span className="inline-block max-w-full truncate rounded bg-black/65 px-1.5 py-0.5 text-[10px] font-medium text-zinc-200">
                        {sourceName}
                    </span>
                </div>
            </div>

            <div className="flex flex-1 flex-col gap-1 p-2.5">
                <h3 className="line-clamp-2 text-xs leading-snug font-semibold text-zinc-100 sm:text-sm">
                    {href ? (
                        <Link href={href} className="card-link hover:text-indigo-300">
                            {title}
                        </Link>
                    ) : (
                        title
                    )}
                </h3>

                {subtitle && <p className="line-clamp-1 text-[11px] text-zinc-400">{subtitle}</p>}

                {badge && <div className="mt-auto pt-1">{badge}</div>}
                {footer && <footer className="mt-1.5 border-t border-zinc-800 pt-1.5">{footer}</footer>}
            </div>
        </article>
    );
}
