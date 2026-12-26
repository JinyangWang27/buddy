import unittest
import warnings


class StoreTest(unittest.TestCase):
    def test_is_open(self) -> None:
        self.assertTrue(True)

    def test_is_closed(self) -> None:
        warnings.warn("the door squeaks", UserWarning, stacklevel=1)
        self.assertEqual("open", "closed", "at night")

    def test_counts(self) -> None:
        for number in range(3):
            with self.subTest(number=number):
                self.assertNotEqual(number, 1)


class TestShelf:
    class TestTop:
        def test_reach(self) -> None:
            assert [1, 2, 3] == [1, 2, 4]
