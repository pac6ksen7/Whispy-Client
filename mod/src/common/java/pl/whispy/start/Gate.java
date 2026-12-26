package pl.whispy.start;

import java.io.IOException;
import java.util.Optional;
import java.util.concurrent.CompletionException;

import net.minecraft.client.Minecraft;
import net.minecraft.client.User;
import net.minecraft.client.gui.components.Button;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.gui.screens.TitleScreen;

/** Pilnuje, żeby przed pierwszą grą na tym komputerze zalogowano się kontem z Minecraftem. */
public final class Gate {
    /** Po nieudanej próbie to samo konto dostaje następną szansę dopiero po tym czasie. */
    private static final long RETRY_AFTER = 15_000;

    private static volatile boolean open = Verified.exists();

    // Reszta stanu należy do wątku gry.
    /** Konto, z którym uruchomiono grę. Nie ma tokenu, więc działa tylko bez internetu. */
    private static User initial;
    private static User checked;
    private static long checkAgainAt;
    private static Object tried;
    private static long triedAt;
    private static String message = "login";
    private static Button button;

    private Gate() {}

    public static boolean closed() {
        return !open;
    }

    /** Wołane przy każdym otwarciu menu głównego i zmianie rozmiaru okna. */
    public static void onTitleScreen() {
        User user = Minecraft.getInstance().getUser();
        if (initial == null) initial = user;
        if (user == initial) {
            login();
        } else if (user != checked || System.currentTimeMillis() >= checkAgainAt) {
            checked = user;
            checkAgainAt = Long.MAX_VALUE;
            verify(user);
        }
    }

    /** Przycisk jest potrzebny, dopóki gra jest zablokowana albo konto nie jest zalogowane. */
    public static boolean needsButton() {
        return closed() || Minecraft.getInstance().getUser() == initial && !message.equals("login");
    }

    public static Button button(Screen parent, int x, int y, int width) {
        button = Button.builder(Texts.get(message), pressed -> openAccounts(parent))
                .bounds(x, y, width, 20)
                .build();
        return button;
    }

    private static void openAccounts(Screen parent) {
        try {
            Screens.open(Accounts.screen(parent));
        } catch (Throwable e) {
            WhispyStart.LOG.warn("Brak ekranu kont: {}", e.toString());
            show("no_accounts_mod");
        }
    }

    private static void login() {
        try {
            Object account = Accounts.choose(initial.getProfileId());
            boolean again = account == tried && System.currentTimeMillis() - triedAt < RETRY_AFTER;
            if (account == null || again) return;
            tried = account;
            triedAt = System.currentTimeMillis();
            message = "working";
            Minecraft minecraft = Minecraft.getInstance();
            Accounts.login(account, () -> minecraft.getUser() != initial, problem -> minecraft.execute(() -> {
                if (problem == null) refresh();
                else show(problem);
            }));
        } catch (Throwable e) {
            WhispyStart.LOG.warn("In-Game Account Switcher nie działa: {}", e.toString());
            message = closed() ? "no_accounts_mod" : "login";
        }
    }

    private static void verify(User user) {
        String token = user.getAccessToken();
        // Konto offline z In-Game Account Switchera niczego nie dowodzi.
        if (token.startsWith("ias:")) {
            message = "login";
            return;
        }
        if (Verified.is(user.getName(), user.getProfileId())) {
            open = true;
            message = "login";
            return;
        }
        message = "working";
        Minecraft minecraft = Minecraft.getInstance();
        Services.owner(token).whenComplete((owner, error) -> minecraft.execute(() -> {
            if (user != minecraft.getUser()) return;
            if (error != null) {
                Throwable cause = error instanceof CompletionException ? error.getCause() : error;
                WhispyStart.LOG.warn("Nie sprawdzono konta: {}",
                        cause instanceof Services.StatusException ? cause.getMessage() : cause.getClass().getSimpleName());
                checkAgainAt = System.currentTimeMillis() + RETRY_AFTER;
                show(describe(cause));
            } else {
                unlock(owner);
            }
        }));
    }

    private static String describe(Throwable cause) {
        if (cause instanceof Services.StatusException e && e.status == 401) return "failed";
        return cause instanceof IOException ? "offline" : "server";
    }

    private static void unlock(Optional<Verified> owner) {
        if (owner.isEmpty()) {
            show("not_owned");
            return;
        }
        try {
            owner.get().save();
        } catch (IOException e) {
            WhispyStart.LOG.warn("Nie zapamiętano konta: {}", e.toString());
        }
        boolean wasClosed = closed();
        open = true;
        message = "login";
        if (wasClosed) refresh();
    }

    /** Zmienia napis bez odświeżania menu, które zaczęłoby logowanie od nowa. */
    private static void show(String key) {
        message = key;
        if (button != null) button.setMessage(Texts.get(key));
    }

    private static void refresh() {
        if (Screens.current() instanceof TitleScreen) Screens.open(new TitleScreen());
    }
}
