package pl.whispy.start;

import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.NoSuchFileException;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import java.util.function.Supplier;

/**
 * Klucz, którym In-Game Account Switcher szyfruje konta. Mod za każdym razem składa go z danych
 * komputera, więc zmiana jego nazwy, dysku albo sieci odcinałaby zapisane konta.
 */
public final class AccountKey {
    private AccountKey() {}

    /** Zwraca klucz zapamiętany przy pierwszym użyciu. Leży obok folderu kont, a nie w nim. */
    public static String keep(String type, Supplier<String> current) {
        Path verified = Verified.file();
        if (verified == null) return current.get();
        Path file = verified.resolveSibling(type.replace(':', '-') + ".key");
        try {
            String saved = Files.readString(file);
            // Pustym kluczem każdy otworzyłby konta.
            if (!saved.isBlank()) return saved;
        } catch (NoSuchFileException e) {
            // Pierwsze użycie na tym komputerze.
        } catch (IOException e) {
            WhispyStart.LOG.warn("Nie odczytano klucza kont: {}", e.toString());
            return current.get();
        }
        String key = current.get();
        try {
            Path temporary = file.resolveSibling(file.getFileName() + ".tmp");
            Files.writeString(temporary, key);
            Files.move(temporary, file, StandardCopyOption.REPLACE_EXISTING, StandardCopyOption.ATOMIC_MOVE);
        } catch (IOException e) {
            WhispyStart.LOG.warn("Nie zapamiętano klucza kont: {}", e.toString());
        }
        return key;
    }
}
