export interface AuthUser {
    id: number;
    name: string;
    email: string;
}

export interface SharedProps {
    name: string;
    status: string | null;
    auth: AuthUser | null;
    allowRegistration: boolean;
    [key: string]: unknown;
}
