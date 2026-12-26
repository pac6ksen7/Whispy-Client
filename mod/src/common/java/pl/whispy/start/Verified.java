package pl.whispy.start;

import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import java.time.Instant;
import java.util.UUID;

import com.google.gson.JsonObject;
import com.google.gson.JsonParser;

/** Zapamiętane na tym komputerze konto, które ma Minecrafta. Nigdy nie zawiera tokenu. */
record Verified(String name, UUID uuid) {
    private static Path file() {
        String path = System.getProperty("whispy.verified");
        return path == null ? null : Path.of(path);
    }

    static boolean exists() {
        Path file = file();
        return file != null && Files.isRegularFile(file);
    }

    /** Czy to konto już sprawdzono. Po zmianie nicku trzeba je zapisać od nowa. */
    static boolean is(String name, UUID uuid) {
        if (!exists()) return false;
        try {
            JsonObject json = JsonParser.parseString(Files.readString(file())).getAsJsonObject();
            return json.get("name").getAsString().equals(name)
                    && json.get("uuid").getAsString().equals(uuid.toString());
        } catch (IOException | RuntimeException e) {
            return false;
        }
    }

    void save() throws IOException {
        Path file = file();
        if (file == null) return;
        JsonObject json = new JsonObject();
        json.addProperty("name", name);
        json.addProperty("uuid", uuid.toString());
        json.addProperty("verifiedAt", Instant.now().toString());
        Path temporary = file.resolveSibling(file.getFileName() + ".tmp");
        Files.writeString(temporary, json.toString());
        Files.move(temporary, file, StandardCopyOption.REPLACE_EXISTING, StandardCopyOption.ATOMIC_MOVE);
    }
}
