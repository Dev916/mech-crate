<?php

use App\Models\User;

test('guests are sent to the admin login page, and it renders', function () {
    $this->get('/admin')->assertRedirect('/admin/login');
    $this->get('/admin/login')->assertOk();
});

test('a listed user with a verified address can open the admin panel', function () {
    config(['admin.emails' => ['admin@example.com']]);
    $admin = User::factory()->create(['email' => 'admin@example.com']);

    $this->actingAs($admin)->get('/admin')->assertOk();
});

test('the list is matched without regard to case', function () {
    config(['admin.emails' => ['Admin@Example.com']]);
    $admin = User::factory()->create(['email' => 'admin@example.com']);

    $this->actingAs($admin)->get('/admin')->assertOk();
});

test('a listed address that is not verified does not get in', function () {
    // Registration is open: anyone can sign up with a listed address that
    // has no account yet. Typing it is not owning it.
    config(['admin.emails' => ['admin@example.com']]);
    $impostor = User::factory()->unverified()->create(['email' => 'admin@example.com']);

    $this->actingAs($impostor)->get('/admin')->assertForbidden();
});

test('a user who is not listed cannot open the admin panel', function () {
    config(['admin.emails' => ['admin@example.com']]);
    $user = User::factory()->create(['email' => 'someone@example.com']);

    $this->actingAs($user)->get('/admin')->assertForbidden();
});

test('with no admins listed, nobody gets in', function () {
    config(['admin.emails' => []]);
    $user = User::factory()->create();

    $this->actingAs($user)->get('/admin')->assertForbidden();
});

test('local development is not a way in', function () {
    config(['admin.emails' => []]);
    app()->detectEnvironment(fn () => 'local');
    $user = User::factory()->create();

    $this->actingAs($user)->get('/admin')->assertForbidden();
});

test('admin:verify marks an existing user verified and makes nobody an admin', function () {
    config(['admin.emails' => []]);
    $user = User::factory()->unverified()->create(['email' => 'first@example.com']);

    $this->artisan('admin:verify', ['email' => 'first@example.com'])
        ->expectsOutputToContain('is verified')
        ->expectsOutputToContain('not in ADMIN_EMAILS')
        ->assertSuccessful();

    expect($user->fresh()->hasVerifiedEmail())->toBeTrue();
    $this->actingAs($user->fresh())->get('/admin')->assertForbidden();

    $this->artisan('admin:verify', ['email' => 'nobody@example.com'])->assertFailed();
});
