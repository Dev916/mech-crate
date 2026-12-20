<?php

namespace App\Console\Commands;

use App\Models\User;
use Illuminate\Console\Command;

class VerifyAdminEmail extends Command
{
    protected $signature = 'admin:verify {email : The address of an existing user}';

    protected $description = 'Mark a user\'s email address as verified, for an admin who cannot receive the verification mail';

    /**
     * Running this takes shell access to the application, which is the
     * out-of-band proof that a web sign-up cannot give. It does not make
     * anyone an admin: the address still has to be listed in ADMIN_EMAILS.
     */
    public function handle(): int
    {
        $user = User::where('email', $this->argument('email'))->first();

        if (! $user) {
            $this->error('No user has that address. Create one first: php artisan make:filament-user');

            return self::FAILURE;
        }

        if (! $user->hasVerifiedEmail()) {
            $user->markEmailAsVerified();
        }

        $this->info("{$user->email} is verified.");

        $listed = in_array(
            mb_strtolower($user->email),
            array_map('mb_strtolower', config('admin.emails', [])),
            true
        );
        if (! $listed) {
            $this->warn('It is not in ADMIN_EMAILS, so it cannot open /admin yet.');
        }

        return self::SUCCESS;
    }
}
