package pl.whispy.start;

import static org.junit.jupiter.api.Assertions.assertEquals;

import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;

import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

class AccountKeyTest {
    @Test
    void firstKeyStaysAfterTheComputerChanges(@TempDir Path folder) throws IOException {
        System.setProperty("whispy.verified", folder.resolve("verified.json").toString());
        assertEquals("stary", AccountKey.keep("ias:v2", () -> "stary"));
        assertEquals("stary", AccountKey.keep("ias:v2", () -> "nowy"));
        // Starszy sposób szyfrowania ma własny klucz.
        assertEquals("inny", AccountKey.keep("ias:v1", () -> "inny"));

        Files.writeString(folder.resolve("ias-v2.key"), "");
        assertEquals("nowy", AccountKey.keep("ias:v2", () -> "nowy"));
    }
}
