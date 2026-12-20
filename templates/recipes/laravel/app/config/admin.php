<?php

return [

    /*
    |--------------------------------------------------------------------------
    | Admin panel access
    |--------------------------------------------------------------------------
    |
    | The email addresses allowed into the Filament panel at /admin outside
    | local development, from ADMIN_EMAILS as a comma-separated list. See
    | App\Models\User::canAccessPanel().
    |
    */

    'emails' => array_values(array_filter(array_map(
        'trim',
        explode(',', (string) env('ADMIN_EMAILS', ''))
    ))),

];
