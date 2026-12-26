package pl.whispy.start;

import java.util.UUID;
import java.util.concurrent.CompletableFuture;
import java.util.function.BooleanSupplier;
import java.util.function.Consumer;
import java.util.regex.Pattern;

import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.screens.Screen;
import ru.vidtu.ias.IAS;
import ru.vidtu.ias.IASMinecraft;
import ru.vidtu.ias.account.Account;
import ru.vidtu.ias.auth.LoginData;
import ru.vidtu.ias.auth.handlers.LoginHandler;
import ru.vidtu.ias.config.IASStorage;
import ru.vidtu.ias.screen.AccountScreen;
import ru.vidtu.ias.utils.exceptions.FriendlyException;

/**
 * Jedyne miejsce, które zna In-Game Account Switcher. Mod może być wyłączony albo mieć nowszą
 * wersję, dlatego wywołujący łapie tu każdy błąd, także brak klas.
 */
final class Accounts {
    /** Tak In-Game Account Switcher opisuje odpowiedź serwera, który nie działa albo ma za duży ruch. */
    private static final Pattern SERVER_PROBLEM = Pattern.compile("Invalid status code: (429|5\\d\\d)");

    private Accounts() {}

    static Screen screen(Screen parent) {
        return new AccountScreen(parent);
    }

    /** Konto, którym warto się zalogować: ostatnio używane, a jeśli go nie ma, ostatnie na liście. */
    static Object choose(UUID last) {
        if (IAS.disabled()) return null;
        Account chosen = null;
        for (Account account : IASStorage.ACCOUNTS) {
            if (account.canLogin() && (chosen == null || !chosen.uuid().equals(last))) chosen = account;
        }
        return chosen;
    }

    /**
     * Loguje w tle, tak jak kliknięcie konta na liście. Token zostaje w pamięci gry.
     *
     * @param finished dostaje klucz komunikatu albo {@code null} po udanym logowaniu
     */
    static void login(Object account, BooleanSupplier cancelled, Consumer<String> finished) {
        LoginHandler handler = new LoginHandler() {
            @Override
            public boolean cancelled() {
                return cancelled.getAsBoolean();
            }

            @Override
            public void stage(String stage, Object... args) {}

            /** Konta z własnym hasłem nie da się otworzyć po cichu. */
            @Override
            public CompletableFuture<String> password() {
                finished.accept("password");
                return CompletableFuture.completedFuture(null);
            }

            @Override
            public void success(LoginData data, boolean changed) {
                if (changed) {
                    IAS.disclaimersStorage();
                    IAS.saveStorage();
                }
                Minecraft minecraft = Minecraft.getInstance();
                minecraft.execute(() -> {
                    if (cancelled.getAsBoolean()) return;
                    // Trwa logowanie rozpoczęte ręcznie i to ono ma wybrać konto.
                    if (Screens.current() instanceof LoginHandler) {
                        finished.accept("login");
                        return;
                    }
                    IASMinecraft.account(minecraft, data)
                            .whenComplete((done, error) -> finished.accept(error == null ? null : "failed"));
                });
            }

            @Override
            public void error(Throwable error) {
                finished.accept(describe(error));
            }
        };
        IAS.executor().execute(() -> ((Account) account).login(handler, null));
    }

    /** Do dziennika trafia tylko nazwa błędu, bo jego opis mógłby zawierać dane logowania. */
    private static String describe(Throwable error) {
        String key = "failed";
        Throwable last = error;
        for (Throwable cause = error; cause != null; cause = cause.getCause()) {
            if (cause instanceof FriendlyException friendly && "ias.error.connect".equals(friendly.key())) {
                key = "offline";
            } else if (SERVER_PROBLEM.matcher(String.valueOf(cause.getMessage())).matches()) {
                key = "server";
            }
            last = cause;
        }
        WhispyStart.LOG.warn("Logowanie nieudane: {} ({})", last.getClass().getSimpleName(), key);
        return key;
    }
}
