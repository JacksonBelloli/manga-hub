import type { ReactNode } from 'react';

export default function MangaGrid({ children }: { children: ReactNode }) {
    return (
        <div className="grid grid-cols-2 gap-2.5 sm:grid-cols-3 sm:gap-3.5 md:grid-cols-4 lg:grid-cols-5 xl:grid-cols-6">
            {children}
        </div>
    );
}

export function MangaGridSkeleton({ count = 12 }: { count?: number }) {
    return (
        <MangaGrid>
            {Array.from({ length: count }).map((_, index) => (
                <div key={index} className="overflow-hidden rounded-lg border border-zinc-800 bg-zinc-900">
                    <div className="aspect-[2/3] w-full animate-pulse bg-zinc-800" />
                    <div className="space-y-1.5 p-2.5">
                        <div className="h-3.5 w-4/5 animate-pulse rounded bg-zinc-800" />
                        <div className="h-3 w-1/2 animate-pulse rounded bg-zinc-800" />
                    </div>
                </div>
            ))}
        </MangaGrid>
    );
}
