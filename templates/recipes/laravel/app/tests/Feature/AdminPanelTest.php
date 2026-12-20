<?php

use App\Models\User;

test('guests are sent to the admin login page, and it renders', function () {
    $this->get('/admin')->assertRedirect('/admin/login');
    $this->get('/admin/login')->assertOk();
});

test('a user listed in ADMIN_EMAILS can open the admin panel', function () {
    config(['admin.emails' => ['admin@example.com']]);
    $admin = User::factory()->create(['email' => 'admin@example.com']);

    $this->actingAs($admin)->get('/admin')->assertOk();
});

test('a user who is not listed cannot open the admin panel', function () {
    config(['admin.emails' => ['admin@example.com']]);
    $user = User::factory()->create(['email' => 'someone@example.com']);

    $this->actingAs($user)->get('/admin')->assertForbidden();
});

test('with no admins listed, nobody gets in outside local development', function () {
    config(['admin.emails' => []]);
    $user = User::factory()->create();

    $this->actingAs($user)->get('/admin')->assertForbidden();
});
