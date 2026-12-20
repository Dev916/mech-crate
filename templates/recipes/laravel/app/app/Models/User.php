<?php

namespace App\Models;

// use Illuminate\Contracts\Auth\MustVerifyEmail;
use Filament\Models\Contracts\FilamentUser;
use Filament\Panel;
use Illuminate\Database\Eloquent\Factories\HasFactory;
use Illuminate\Foundation\Auth\User as Authenticatable;
use Illuminate\Notifications\Notifiable;
use Laravel\Fortify\TwoFactorAuthenticatable;

class User extends Authenticatable implements FilamentUser
{
    /** @use HasFactory<\Database\Factories\UserFactory> */
    use HasFactory, Notifiable, TwoFactorAuthenticatable;

    /**
     * The attributes that are mass assignable.
     *
     * @var list<string>
     */
    protected $fillable = [
        'name',
        'email',
        'password',
    ];

    /**
     * The attributes that should be hidden for serialization.
     *
     * @var list<string>
     */
    protected $hidden = [
        'password',
        'two_factor_secret',
        'two_factor_recovery_codes',
        'remember_token',
    ];

    /**
     * Who may open the admin panel at /admin.
     *
     * A user whose address is listed in ADMIN_EMAILS (comma separated) AND
     * has been verified. Both, in every environment:
     *
     * - Listed alone is not enough. Registration is open and an address is
     *   whatever its owner typed, so anyone could register with, or change
     *   their email to, a listed address that has no account yet.
     * - There is no shortcut for local development. A server left on
     *   APP_ENV=local would otherwise open the panel to every account.
     *
     * With no address listed, nobody gets in. To verify the first admin
     * without a mail server, run `php artisan admin:verify <email>`.
     */
    public function canAccessPanel(Panel $panel): bool
    {
        if (! $this->hasVerifiedEmail()) {
            return false;
        }

        $admins = array_map('mb_strtolower', config('admin.emails', []));

        return in_array(mb_strtolower((string) $this->email), $admins, true);
    }

    /**
     * Get the attributes that should be cast.
     *
     * @return array<string, string>
     */
    protected function casts(): array
    {
        return [
            'email_verified_at' => 'datetime',
            'password' => 'hashed',
            'two_factor_confirmed_at' => 'datetime',
        ];
    }
}
